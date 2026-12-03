use axum::{
    Json, Router,
    extract::{FromRequestParts, OptionalFromRequestParts, State},
    http::{StatusCode, request::Parts},
    routing::{delete, get, patch, post, put},
};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use neo4rs::query;
use serde::{Deserialize, Serialize};

use crate::state::AppState;

mod config;
use config::{CONFIG_COLUMNS, Config};
pub mod cognito;
use cognito::Tokens;
pub mod phone_code;
pub mod api_keys;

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
        .route("/public", put(set_public))
        .route("/config", patch(config::update_config))
        .route("/keys", get(api_keys::list).post(api_keys::create))
        .route("/keys/{id}", delete(api_keys::revoke))
}

pub const TOKEN_HEADER: &str = "x-atlas-token";

//the logged in user. Add it as a handler argument to require a valid token: a Cognito access token from the
//accounts pool (cognito.rs), sent in x-atlas-token, since CloudFront signs its requests to the api in Authorization
pub struct AuthUser {
    pub person_id: String,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = (StatusCode, String);

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = parts.headers.get(TOKEN_HEADER)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| (StatusCode::UNAUTHORIZED, "Your session has expired. Please log in again.".to_string()))?;
        let sub = state.cognito.verify(token).await?;
        Ok(AuthUser { person_id: state.cognito.person_id(&state.graph, &sub).await? })
    }
}

//Option<AuthUser> for handlers anyone can call: None without a token, still rejected for a bad one
impl OptionalFromRequestParts<AppState> for AuthUser {
    type Rejection = (StatusCode, String);

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Option<Self>, Self::Rejection> {
        if !parts.headers.contains_key(TOKEN_HEADER) {
            return Ok(None);
        }
        <AuthUser as FromRequestParts<AppState>>::from_request_parts(parts, state).await.map(Some)
    }
}

//a logged in user whose Person has admin: true. Add it as a handler argument (or a route_layer) to require
//an admin. Checked against the graph on every request, so taking admin away works immediately
pub struct AdminUser {
    pub person_id: String,
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = (StatusCode, String);

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let internal = |e: &dyn std::fmt::Display| {
            tracing::error!("{e}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
        };
        let user = <AuthUser as FromRequestParts<AppState>>::from_request_parts(parts, state).await?;
        match is_admin(state, &user.person_id).await.map_err(|e| internal(&e))? {
            true => Ok(AdminUser { person_id: user.person_id }),
            false => Err((StatusCode::FORBIDDEN, "You don't have access to that.".to_string())),
        }
    }
}

//whether the Person has admin: true, for a handler that lets an admin do more than other users
pub async fn is_admin(state: &AppState, person_id: &str) -> Result<bool, neo4rs::Error> {
    let mut rows = state.graph.execute(query("
        MATCH (p:Person) WHERE p.id = $id AND p.admin = true
        RETURN p.id AS id
    ")
        .param("id", person_id)
    ).await?;
    Ok(rows.next().await?.is_some())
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
    admin: bool, //set by hand in the graph, unlocks /admin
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
    let sub = state.cognito.verify(&tokens.access_token).await?;
    let mut rows = state.graph.execute(query(&format!("
        MATCH (p:Person {{cognitoSub: $sub}})
        OPTIONAL MATCH (p)-[:HAS_CONFIG]->(c:PersonConfig)
        RETURN p.id AS id, p.phone AS phone, p.firstName AS first_name, p.lastName AS last_name, p.email AS email,
               p.birthday AS birthday, p.username AS username, coalesce(p.public, false) AS public, coalesce(p.admin, false) AS admin,
               {CONFIG_COLUMNS}
    ")).param("sub", sub)).await.map_err(internal)?;
    //a user with no Person is an account whose signup didn't finish
    let row = rows.next().await.map_err(internal)?
        .ok_or_else(|| (StatusCode::UNAUTHORIZED, "That phone number and password don't match an account.".to_string()))?;
    Ok(AuthResponse {
        token: tokens.access_token,
        refresh_token: tokens.refresh_token.ok_or_else(|| internal("signing in gave back no refresh token"))?,
        expires_at: tokens.expires_at,
        person: row.to::<Person>().map_err(internal)?,
        config: row.to::<Config>().map_err(internal)?,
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
        let mut created = state.graph.execute(query("
            CALL {
                OPTIONAL MATCH (s:Person)-[:HAS_CONFIG]->(c:PersonConfig)
                WHERE s.username IS NULL AND ($email IN coalesce(c.emails, []) OR $phone IN coalesce(c.phones, []))
                RETURN s.id AS stub LIMIT 1
            }
            MERGE (p:Person {id: coalesce(stub, randomUUID())})
            SET p.phone = $phone, p.firstName = $firstName, p.lastName = $lastName, p.email = $email, p.birthday = $birthday,
                p.username = $username, p.cognitoSub = $sub, p.createdDate = datetime(), p.credits = $credits
            REMOVE p.name, p.createdAt
            WITH p
            CALL {
                WITH p
                OPTIONAL MATCH (p)-[:HAS_CONFIG]->(c:PersonConfig)
                REMOVE c.emails, c.phones, c.linkedin
            }
            WITH p
            CALL {
                WITH p
                OPTIONAL MATCH (code:PhoneCode {phone: p.phone})
                DELETE code
            }
            RETURN p.id AS id
        ")
            .param("phone", phone.as_str())
            .param("username", username)
            .param("firstName", first_name)
            .param("lastName", last_name)
            .param("email", email)
            .param("birthday", birthday)
            .param("sub", sub)
            .param("credits", crate::credits::FREE_CREDITS)
        ).await.map_err(constraint_failed)?;
        created.next().await.map_err(constraint_failed)?.ok_or_else(|| internal("person was not created"))
    }.await;
    //an account that couldn't be made in the graph takes its Cognito user with it, so they can sign up again
    if let Err(e) = created {
        state.cognito.delete_user(&cognito_user).await;
        return Err(e);
    }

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
    state.graph.run(query("MATCH (code:PhoneCode {phone: $phone}) DELETE code").param("phone", phone.as_str()))
        .await.map_err(internal)?;
    let tokens = state.cognito.sign_in(&phone, &body.password).await?;
    Ok(Json(session(&state, tokens).await?))
}

//who the token belongs to, with their settings, for checking a stored token when the app loads
pub async fn me(State(state): State<AppState>, user: AuthUser) -> Result<Json<Session>, (StatusCode, String)> {
    let internal = |e: &dyn std::fmt::Display| {
        tracing::error!("{e}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
    };

    let mut rows = state.graph.execute(query(&format!("
        MATCH (p:Person {{id: $id}})
        OPTIONAL MATCH (p)-[:HAS_CONFIG]->(c:PersonConfig)
        RETURN p.id AS id, p.phone AS phone, p.firstName AS first_name, p.lastName AS last_name, p.email AS email,
               p.birthday AS birthday, p.username AS username, coalesce(p.public, false) AS public, coalesce(p.admin, false) AS admin,
               {CONFIG_COLUMNS}
    "))
        .param("id", user.person_id)
    ).await.map_err(|e| internal(&e))?;

    match rows.next().await.map_err(|e| internal(&e))? {
        Some(row) => Ok(Json(Session {
            person: row.to::<Person>().map_err(|e| internal(&e))?,
            config: row.to::<Config>().map_err(|e| internal(&e))?,
        })),
        None => Err((StatusCode::UNAUTHORIZED, "Your session has expired. Please log in again.".to_string())), //token for a deleted Person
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
    let internal = |e: &dyn std::fmt::Display| {
        tracing::error!("{e}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
    };
    let mut rows = state.graph.execute(query("
        MATCH (p:Person {id: $id})
        SET p.public = $public
        RETURN p.id AS id, p.phone AS phone, p.firstName AS first_name, p.lastName AS last_name, p.email AS email,
               p.birthday AS birthday, p.username AS username, coalesce(p.public, false) AS public, coalesce(p.admin, false) AS admin
    ")
        .param("id", user.person_id)
        .param("public", body.public)
    ).await.map_err(|e| internal(&e))?;
    let row = rows.next().await.map_err(|e| internal(&e))?
        .ok_or_else(|| (StatusCode::UNAUTHORIZED, "Your session has expired. Please log in again.".to_string()))?;
    Ok(Json(row.to::<Person>().map_err(|e| internal(&e))?))
}

