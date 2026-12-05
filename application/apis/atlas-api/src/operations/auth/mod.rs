use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use atlas_shared::{accounts, store::{self, PHONE_CODES, s}};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use neo4rs::query;
use serde::{Deserialize, Serialize};

use crate::state::AppState;

pub mod cognito;
use cognito::Tokens;
pub mod phone_code;

use crate::operations::settings::Config;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/send-code", post(phone_code::send_code))
        .route("/create-user", post(create_user))
        .route("/login", post(login))
        .route("/refresh", post(refresh))
        .route("/logout", post(logout))
        .route("/send-reset-code", post(phone_code::send_reset_code))
        .route("/reset-password", post(reset_password))
        .route("/me", get(me))
}

//the signed in person, and a signed in admin: add one as a handler argument to require it. Tokens are checked by
//atlas_shared::auth, which every API people sign in to shares
pub use atlas_shared::auth::{AdminUser, AuthUser, TOKEN_HEADER};

//whether a person is an admin, for a handler that lets an admin do more than other users
pub async fn is_admin(state: &AppState, person_id: &str) -> Result<bool, atlas_shared::BoxError> {
    accounts::is_admin(&state.db, person_id).await
}

#[derive(Serialize, Deserialize)]
pub struct Person {
    id: String,
    phone: String,
    first_name: String,
    last_name: String,
    email: String,
    birthday: NaiveDate,
    username: String,
    public: bool, //whether anyone can see their profile at /u/{username}
    #[serde(default)]
    admin: bool, //set by hand on their account, unlocks /admin
}

//what's shown of a Person, read from the Person `p`. `admin` comes from their account
const PERSON_COLUMNS: &str = "p.id AS id, p.phone AS phone, p.firstName AS first_name, p.lastName AS last_name, p.email AS email,
    p.birthday AS birthday, p.username AS username, coalesce(p.public, false) AS public";

//who's signed in, with their settings, from their Person in the graph and their account
async fn signed_in(state: &AppState, person_id: &str) -> Result<(Person, Config), (StatusCode, String)> {
    let mut rows = state.graph.execute(query(&format!("MATCH (p:Person {{id: $id}}) RETURN {PERSON_COLUMNS}"))
        .param("id", person_id)).await.map_err(internal)?;
    //a token for a Person that's gone
    let row = rows.next().await.map_err(internal)?.ok_or_else(atlas_shared::auth::expired)?;
    let mut person = row.to::<Person>().map_err(internal)?;
    let account = accounts::get(&state.db, person_id).await.map_err(internal)?.ok_or_else(atlas_shared::auth::expired)?;
    person.admin = account.bool("admin");
    Ok((person, Config::from(&account)))
}

//who is logged in, with their settings in the app
#[derive(Serialize)]
pub struct Session {
    person: Person,
    config: Config,
}

//a signed in session: the access token to send in x-atlas-token until expires_at, and the refresh token that gets the
//next one from POST /auth/refresh
#[derive(Serialize)]
pub struct AuthResponse {
    token: String,
    refresh_token: String,
    expires_at: DateTime<Utc>,
    person: Person,
    config: Config,
}

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

//the session for tokens just signed in with, with the Person and settings of whoever they belong to
async fn session(state: &AppState, tokens: Tokens) -> Result<AuthResponse, (StatusCode, String)> {
    let sub = state.auth.verify(&tokens.access_token).await?;
    //a user with no account is one whose signup didn't finish
    let person_id = state.auth.person_id(&sub).await
        .map_err(|_| (StatusCode::UNAUTHORIZED, "That phone number and password don't match an account.".to_string()))?;
    let (person, config) = signed_in(state, &person_id).await?;
    Ok(AuthResponse {
        token: tokens.access_token,
        refresh_token: tokens.refresh_token.ok_or_else(|| internal("signing in gave back no refresh token"))?,
        expires_at: tokens.expires_at,
        person,
        config,
    })
}

fn check_password(password: &str) -> Result<(), (StatusCode, String)> {
    if (8..=128).contains(&password.chars().count()) {
        Ok(())
    } else {
        Err((StatusCode::BAD_REQUEST, "Your password needs to be between 8 and 128 characters.".to_string()))
    }
}

//E.164: + then 8-15 digits starting with a country code. Spaces, dashes, dots and brackets are ignored
fn normalize_phone(raw: &str) -> Result<String, (StatusCode, String)> {
    let phone: String = raw.chars().filter(|c| !matches!(c, ' ' | '-' | '.' | '(' | ')')).collect();
    match phone.strip_prefix('+') {
        Some(d) if (8..=15).contains(&d.len()) && d.chars().all(|c| c.is_ascii_digit()) && !d.starts_with('0') => Ok(phone),
        _ => Err((StatusCode::BAD_REQUEST, "That doesn't look like a valid phone number. Check the country code and number.".to_string())),
    }
}

//3-30 lowercase letters, digits, _ or -. No dots, so /u/{username} isn't mistaken for a file
fn normalize_username(raw: &str) -> Result<String, (StatusCode, String)> {
    let username = raw.trim().to_lowercase();
    if (3..=30).contains(&username.len()) && username.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        Ok(username)
    } else {
        Err((StatusCode::BAD_REQUEST, "Your username needs to be 3 to 30 letters, numbers, _ or -.".to_string()))
    }
}

//the Person uniqueness constraints reject a phone, email or username that's already taken.
//Neo4j can report it when the query is sent or when its row is read, so both go through this
fn constraint_failed(e: neo4rs::Error) -> (StatusCode, String) {
    match e {
        neo4rs::Error::Neo4j(e) if e.code() == "Neo.ClientError.Schema.ConstraintValidationFailed" => {
            let taken = ["email", "username"].into_iter().find(|f| e.message().contains(&format!("`{f}`"))).unwrap_or("phone number");
            (StatusCode::CONFLICT, format!("There's already an account with that {taken}."))
        }
        e => {
            tracing::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
        }
    }
}

#[derive(Deserialize)]
pub struct CreateUserPayload {
    phone: String,
    code: String, //the one texted to the phone by POST /auth/send-code
    password: String,
    first_name: String,
    last_name: String,
    birthday: String, //YYYY-MM-DD
    email: String,
    username: String,
}

pub async fn create_user(
    State(state): State<AppState>,
    Json(body): Json<CreateUserPayload>,
) -> Result<(StatusCode, Json<AuthResponse>), (StatusCode, String)> {
    let bad = |message: &str| (StatusCode::BAD_REQUEST, message.to_string());

    let phone = normalize_phone(&body.phone)?;
    let username = normalize_username(&body.username)?;
    let email = body.email.trim().to_lowercase();
    let first_name = body.first_name.trim().to_string();
    let last_name = body.last_name.trim().to_string();
    let birthday = NaiveDate::parse_from_str(body.birthday.trim(), "%Y-%m-%d")
        .map_err(|_| bad("That doesn't look like a valid birthday."))?;

    let email_valid = email.split_once('@')
        .is_some_and(|(local, domain)| !local.is_empty() && domain.contains('.') && !domain.contains('@'));
    if !email_valid || email.contains(char::is_whitespace) {
        return Err(bad("That doesn't look like a valid email address."));
    }
    if first_name.is_empty() || last_name.is_empty() || first_name.len() > 100 || last_name.len() > 100 {
        return Err(bad("First and last name need to be between 1 and 100 characters."));
    }
    if birthday.year() < 1900 || birthday > Utc::now().date_naive() {
        return Err(bad("Your birthday has to be between 1900 and today."));
    }
    check_password(&body.password)?;
    phone_code::check_code(&state, &phone, &body.code).await?;

    //a username or email that's taken is refused before the Cognito user is made. The uniqueness constraints still
    //catch two signups racing for one
    let mut taken = state.graph.execute(query("
        OPTIONAL MATCH (u:Person {username: $username})
        OPTIONAL MATCH (e:Person {email: $email})
        RETURN u IS NOT NULL AS username, e IS NOT NULL AS email
    ").param("username", username.as_str()).param("email", email.as_str())).await.map_err(internal)?;
    let taken = taken.next().await.map_err(internal)?.ok_or_else(|| internal("no row from the taken check"))?;
    for field in ["username", "email"] {
        if taken.get::<bool>(field).map_err(internal)? {
            return Err((StatusCode::CONFLICT, format!("There's already an account with that {field}.")));
        }
    }

    let (cognito_user, sub) = state.cognito.create_user(&phone, &email, &body.password).await?;

    //a stub already in other people's people at this email or phone becomes this account, and what was imported about
    //them gives way to what they set (documentation/architecture/social.md)
    let created = async {
        let mut stub = state.graph.execute(query("
            OPTIONAL MATCH (s:Person)
            WHERE s.username IS NULL AND ($email IN coalesce(s.emails, []) OR $phone IN coalesce(s.phones, []))
            RETURN s.id AS stub LIMIT 1
        ").param("email", email.as_str()).param("phone", phone.as_str())).await.map_err(internal)?;
        let stub: Option<String> = stub.next().await.map_err(internal)?.map(|row| row.get("stub")).transpose().map_err(internal)?.flatten();
        let person_id = stub.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

        //the account first: one for this Person already is a signup racing this one for the same stub
        accounts::create(&state.db, &person_id, &sub, crate::operations::credits::FREE_CREDITS).await
            .map_err(|_| (StatusCode::CONFLICT, "There's already an account with that phone number.".to_string()))?;
        let person = async {
            let mut created = state.graph.execute(query("
                MERGE (p:Person {id: $id})
                SET p:Profile, p.phone = $phone, p.firstName = $firstName, p.lastName = $lastName, p.email = $email,
                    p.birthday = $birthday, p.username = $username, p.createdDate = datetime()
                REMOVE p.name, p.createdAt, p.emails, p.phones, p.linkedin
                RETURN p.id AS id
            ")
                .param("id", person_id.as_str())
                .param("phone", phone.as_str())
                .param("username", username)
                .param("firstName", first_name)
                .param("lastName", last_name)
                .param("email", email)
                .param("birthday", birthday)
            ).await.map_err(constraint_failed)?;
            created.next().await.map_err(constraint_failed)?.ok_or_else(|| internal("person was not created"))
        }.await;
        if person.is_err() && let Err(e) = accounts::delete(&state.db, &person_id).await {
            tracing::error!(person_id, "couldn't delete the account of a Person that wasn't made: {e}");
        }
        person
    }.await;
    //an account that couldn't be made takes its Cognito user with it, so they can sign up again
    if let Err(e) = created {
        state.cognito.delete_user(&cognito_user).await;
        return Err(e);
    }
    forget_code(&state, &phone).await;

    let tokens = state.cognito.sign_in(&phone, &body.password).await?;
    Ok((StatusCode::CREATED, Json(session(&state, tokens).await?)))
}

#[derive(Deserialize)]
pub struct LoginPayload {
    phone: String,
    password: String,
}

pub async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginPayload>,
) -> Result<Json<AuthResponse>, (StatusCode, String)> {
    let phone = normalize_phone(&body.phone)?;
    let tokens = state.cognito.sign_in(&phone, &body.password).await?;
    Ok(Json(session(&state, tokens).await?))
}

#[derive(Deserialize)]
pub struct RefreshPayload {
    refresh_token: String,
}

//the next access token, sent when the last one runs out
#[derive(Serialize)]
pub struct Refreshed {
    token: String,
    expires_at: DateTime<Utc>,
}

pub async fn refresh(
    State(state): State<AppState>,
    Json(body): Json<RefreshPayload>,
) -> Result<Json<Refreshed>, (StatusCode, String)> {
    let tokens = state.cognito.refresh(&body.refresh_token).await?;
    Ok(Json(Refreshed { token: tokens.access_token, expires_at: tokens.expires_at }))
}

//ends the session the refresh token belongs to. Its access token keeps working until it runs out, within the hour
pub async fn logout(State(state): State<AppState>, Json(body): Json<RefreshPayload>) -> StatusCode {
    state.cognito.revoke(&body.refresh_token).await;
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
pub struct ResetPasswordPayload {
    phone: String,
    code: String, //the one texted to the phone by POST /auth/send-reset-code
    password: String,
}

//sets a new password for the account at a phone, once they've shown they have it, signs them out everywhere else, and
//signs them in
pub async fn reset_password(
    State(state): State<AppState>,
    Json(body): Json<ResetPasswordPayload>,
) -> Result<Json<AuthResponse>, (StatusCode, String)> {
    let phone = normalize_phone(&body.phone)?;
    check_password(&body.password)?;
    phone_code::check_code(&state, &phone, &body.code).await?;
    state.cognito.set_password(&phone, &body.password).await?;
    state.cognito.sign_out_everywhere(&phone).await?;
    forget_code(&state, &phone).await;
    let tokens = state.cognito.sign_in(&phone, &body.password).await?;
    Ok(Json(session(&state, tokens).await?))
}

//who the token belongs to, with their settings, for checking a stored token when the app loads
pub async fn me(State(state): State<AppState>, user: AuthUser) -> Result<Json<Session>, (StatusCode, String)> {
    let (person, config) = signed_in(&state, &user.person_id).await?;
    Ok(Json(Session { person, config }))
}

//the code texted to a phone, once it's been used. One that can't be removed runs out on its own
async fn forget_code(state: &AppState, phone: &str) {
    if let Err(e) = state.db.delete_item().table_name(PHONE_CODES).key("phone", s(phone)).send().await {
        tracing::warn!("couldn't remove a used phone code: {}", store::error(e));
    }
}

#[derive(Deserialize)]
pub struct PublicPayload {
    public: bool,
}

//opts the person's profile in or out of being seen by anyone. Private until they turn it on
pub async fn set_public(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PublicPayload>,
) -> Result<Json<Person>, (StatusCode, String)> {
    state.graph.run(query("MATCH (p:Person {id: $id}) SET p.public = $public")
        .param("id", user.person_id.as_str())
        .param("public", body.public)
    ).await.map_err(internal)?;
    Ok(Json(signed_in(&state, &user.person_id).await?.0))
}
