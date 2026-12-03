//The Cognito user pool accounts live in (infrastructure/cognito.tf). The api makes each user with its phone verified
//by the api's own texted code, sets and resets its password, signs it in and out, and checks the access tokens the
//pool issues. A token's `sub` is the user's, and the Person with that `cognitoSub` is who's calling
use std::{
    collections::HashMap,
    fmt::Display,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use aws_sdk_cognitoidentityprovider::{
    Client,
    error::{DisplayErrorContext, ProvideErrorMetadata},
    types::{AttributeType, AuthFlowType, AuthenticationResultType, MessageActionType},
};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use neo4rs::{Graph, query};
use serde::Deserialize;
use tokio::sync::RwLock;

//how soon the pool's keys can be fetched again for a token signed with a key that isn't among them
const REFETCH_KEYS_AFTER: Duration = Duration::from_secs(300);

#[derive(Clone)]
pub struct Cognito {
    client: Client,
    user_pool_id: String,
    client_id: String,
    issuer: String,
    http: reqwest::Client,
    keys: Arc<RwLock<Option<(JwkSet, Instant)>>>, //the pool's public keys, fetched the first time a token is checked
    people: Arc<Mutex<HashMap<String, String>>>, //each sub seen to its Person's id, which never changes
}

//a signed in session: the access token sent with every request, and the refresh token that gets the next one
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>, //only when signing in. Refreshing keeps the one they have
    pub expires_at: DateTime<Utc>,
}

//what the api reads from an access token
#[derive(Deserialize)]
struct AccessClaims {
    sub: String,
    token_use: String,
    client_id: String,
}

type Refusal = (StatusCode, String);

fn internal(e: impl Display) -> Refusal {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn expired() -> Refusal {
    (StatusCode::UNAUTHORIZED, "Your session has expired. Please log in again.".to_string())
}

fn attribute(name: &str, value: &str) -> Result<AttributeType, Refusal> {
    AttributeType::builder().name(name).value(value).build().map_err(internal)
}

impl Cognito {
    //the pool's region is the start of its id, such as us-east-1 in us-east-1_AbC123
    pub async fn new(user_pool_id: String, client_id: String, http: reqwest::Client) -> Cognito {
        let region = user_pool_id.split('_').next().unwrap_or_default().to_string();
        let config = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(aws_config::Region::new(region.clone()))
            .load()
            .await;
        Cognito {
            client: Client::new(&config),
            issuer: format!("https://cognito-idp.{region}.amazonaws.com/{user_pool_id}"),
            user_pool_id,
            client_id,
            http,
            keys: Arc::new(RwLock::new(None)),
            people: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    //makes the user for a new account, with its phone verified and its password set, and gives back its username
    //and sub. A phone that already has a user is a 409
    pub async fn create_user(&self, phone: &str, email: &str, password: &str) -> Result<(String, String), Refusal> {
        let created = self.client.admin_create_user()
            .user_pool_id(&self.user_pool_id)
            .username(phone)
            .message_action(MessageActionType::Suppress)
            .user_attributes(attribute("phone_number", phone)?)
            .user_attributes(attribute("phone_number_verified", "true")?)
            .user_attributes(attribute("email", email)?)
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(s) if s.is_username_exists_exception() =>
                    (StatusCode::CONFLICT, "There's already an account with that phone number.".to_string()),
                _ => internal(DisplayErrorContext(e)),
            })?;
        let user = created.user().ok_or_else(|| internal("AdminCreateUser gave back no user"))?;
        let username = user.username().ok_or_else(|| internal("the new user has no username"))?.to_string();
        let sub = user.attributes().iter().find(|a| a.name() == "sub").and_then(|a| a.value())
            .ok_or_else(|| internal("the new user has no sub"))?.to_string();
        if let Err(e) = self.set_password(&username, password).await {
            self.delete_user(&username).await;
            return Err(e);
        }
        Ok((username, sub))
    }

    //removes a user, for an account that couldn't be finished. A failure is logged, and the user stays
    pub async fn delete_user(&self, username: &str) {
        if let Err(e) = self.client.admin_delete_user().user_pool_id(&self.user_pool_id).username(username).send().await {
            tracing::error!(username, "couldn't delete the cognito user: {}", DisplayErrorContext(e));
        }
    }

    //sets the password they sign in with. `username` is the user's, or its phone
    pub async fn set_password(&self, username: &str, password: &str) -> Result<(), Refusal> {
        self.client.admin_set_user_password()
            .user_pool_id(&self.user_pool_id)
            .username(username)
            .password(password)
            .permanent(true)
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(s) if s.is_invalid_password_exception() =>
                    (StatusCode::BAD_REQUEST, "Your password needs to be between 8 and 128 characters.".to_string()),
                _ => internal(DisplayErrorContext(e)),
            })?;
        Ok(())
    }

    //signs them out everywhere: every refresh token they have stops working, and access tokens run out within the hour
    pub async fn sign_out_everywhere(&self, phone: &str) -> Result<(), Refusal> {
        self.client.admin_user_global_sign_out().user_pool_id(&self.user_pool_id).username(phone).send().await
            .map_err(|e| internal(DisplayErrorContext(e)))?;
        Ok(())
    }

    pub async fn sign_in(&self, phone: &str, password: &str) -> Result<Tokens, Refusal> {
        let signed_in = self.client.admin_initiate_auth()
            .user_pool_id(&self.user_pool_id)
            .client_id(&self.client_id)
            .auth_flow(AuthFlowType::AdminUserPasswordAuth)
            .auth_parameters("USERNAME", phone)
            .auth_parameters("PASSWORD", password)
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(s) if s.is_not_authorized_exception() || s.is_user_not_found_exception() =>
                    (StatusCode::UNAUTHORIZED, "That phone number and password don't match an account.".to_string()),
                Some(s) if s.is_too_many_requests_exception() =>
                    (StatusCode::TOO_MANY_REQUESTS, "That's a lot of tries. Give it a few minutes and try again.".to_string()),
                _ => internal(DisplayErrorContext(e)),
            })?;
        tokens(signed_in.authentication_result(), signed_in.challenge_name().map(|c| c.as_str()))
    }

    //the next access token for a refresh token
    pub async fn refresh(&self, refresh_token: &str) -> Result<Tokens, Refusal> {
        let refreshed = self.client.admin_initiate_auth()
            .user_pool_id(&self.user_pool_id)
            .client_id(&self.client_id)
            .auth_flow(AuthFlowType::RefreshTokenAuth)
            .auth_parameters("REFRESH_TOKEN", refresh_token)
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(s) if s.is_not_authorized_exception() || s.is_user_not_found_exception() => expired(),
                _ => internal(DisplayErrorContext(e)),
            })?;
        tokens(refreshed.authentication_result(), refreshed.challenge_name().map(|c| c.as_str()))
    }

    //ends the session a refresh token belongs to. One that's already been revoked or has run out is fine
    pub async fn revoke(&self, refresh_token: &str) {
        let revoked = self.client.revoke_token().client_id(&self.client_id).token(refresh_token).send().await;
        if let Err(e) = revoked
            && e.code() != Some("UnsupportedTokenTypeException")
        {
            tracing::warn!("couldn't revoke a refresh token: {}", DisplayErrorContext(e));
        }
    }

    //the sub of a valid access token from the pool's client. Anything else is a 401
    pub async fn verify(&self, token: &str) -> Result<String, Refusal> {
        let kid = decode_header(token).ok().and_then(|header| header.kid).ok_or_else(expired)?;
        let key = self.key(&kid).await?.ok_or_else(expired)?;
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[&self.issuer]);
        validation.validate_aud = false; //access tokens carry client_id rather than aud, checked below
        let claims = decode::<AccessClaims>(token, &key, &validation).map_err(|_| expired())?.claims;
        if claims.token_use != "access" || claims.client_id != self.client_id {
            return Err(expired());
        }
        Ok(claims.sub)
    }

    //the id of the Person a sub belongs to. A sub with no Person, such as one whose account was deleted, is a 401
    pub async fn person_id(&self, graph: &Graph, sub: &str) -> Result<String, Refusal> {
        if let Some(id) = self.people.lock().map_err(internal)?.get(sub) {
            return Ok(id.clone());
        }
        let mut rows = graph.execute(query("MATCH (p:Person {cognitoSub: $sub}) RETURN p.id AS id").param("sub", sub))
            .await.map_err(internal)?;
        let id: String = rows.next().await.map_err(internal)?.ok_or_else(expired)?.get("id").map_err(internal)?;
        self.people.lock().map_err(internal)?.insert(sub.to_string(), id.clone());
        Ok(id)
    }

    //the pool's key a token was signed with, fetching the keys the first time and again when a key is new to us
    async fn key(&self, kid: &str) -> Result<Option<DecodingKey>, Refusal> {
        let find = |keys: &JwkSet| keys.find(kid).and_then(|jwk| DecodingKey::from_jwk(jwk).ok());
        if let Some((keys, fetched)) = self.keys.read().await.as_ref() {
            if let Some(key) = find(keys) {
                return Ok(Some(key));
            }
            if fetched.elapsed() < REFETCH_KEYS_AFTER {
                return Ok(None);
            }
        }
        let url = format!("{}/.well-known/jwks.json", self.issuer);
        let keys: JwkSet = self.http.get(&url).send().await.and_then(|r| r.error_for_status()).map_err(internal)?
            .json().await.map_err(internal)?;
        let key = find(&keys);
        *self.keys.write().await = Some((keys, Instant::now()));
        Ok(key)
    }
}

fn tokens(result: Option<&AuthenticationResultType>, challenge: Option<&str>) -> Result<Tokens, Refusal> {
    let result = result.ok_or_else(|| internal(format!("cognito asked for a {challenge:?} challenge instead of signing in")))?;
    Ok(Tokens {
        access_token: result.access_token().ok_or_else(|| internal("cognito gave back no access token"))?.to_string(),
        refresh_token: result.refresh_token().map(str::to_string),
        expires_at: Utc::now() + chrono::Duration::seconds(result.expires_in().into()),
    })
}
