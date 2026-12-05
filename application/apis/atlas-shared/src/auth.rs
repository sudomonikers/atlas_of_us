//Who's signed in, for every API a person calls from a site: the hub's atlas-api and each spoke's. People sign in through
//atlas-api, as users of the accounts pool in Cognito (infrastructure/cognito.tf), and send the access token in
//x-atlas-token, since CloudFront signs its requests to each API in Authorization. A token is checked against the pool's
//published keys, its issuer, token_use and client_id, and its `sub` is found among the accounts (accounts.rs).
//An API's state implements `SignedIn`, and a handler takes `AuthUser`, `Option<AuthUser>` or `AdminUser`
use std::{
    collections::HashMap,
    fmt::Display,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    extract::{FromRequestParts, OptionalFromRequestParts},
    http::{StatusCode, request::Parts},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use serde::Deserialize;
use tokio::sync::RwLock;

use crate::accounts;

pub const TOKEN_HEADER: &str = "x-atlas-token";

//how soon the pool's keys can be fetched again for a token signed with a key that isn't among them
const REFETCH_KEYS_AFTER: Duration = Duration::from_secs(300);

type Refusal = (StatusCode, String);

fn internal(e: impl Display) -> Refusal {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

pub fn expired() -> Refusal {
    (StatusCode::UNAUTHORIZED, "Your session has expired. Please log in again.".to_string())
}

//checks access tokens from the accounts pool, and finds whose they are
#[derive(Clone)]
pub struct Auth {
    issuer: String,
    client_id: String,
    http: reqwest::Client,
    db: aws_sdk_dynamodb::Client,
    keys: Arc<RwLock<Option<(JwkSet, Instant)>>>, //the pool's public keys, fetched the first time a token is checked
    people: Arc<Mutex<HashMap<String, String>>>, //each sub seen to its Person's id, which never changes
}

//what's read from an access token
#[derive(Deserialize)]
struct AccessClaims {
    sub: String,
    token_use: String,
    client_id: String,
}

impl Auth {
    //the pool's region is the start of its id, such as us-east-1 in us-east-1_AbC123
    pub fn new(user_pool_id: &str, client_id: String, http: reqwest::Client, db: aws_sdk_dynamodb::Client) -> Auth {
        let region = user_pool_id.split('_').next().unwrap_or_default();
        Auth {
            issuer: format!("https://cognito-idp.{region}.amazonaws.com/{user_pool_id}"),
            client_id,
            http,
            db,
            keys: Arc::new(RwLock::new(None)),
            people: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    //from COGNITO_USER_POOL_ID and COGNITO_CLIENT_ID. An API that people sign in to can't start without them
    pub fn from_env(http: reqwest::Client, db: aws_sdk_dynamodb::Client) -> Auth {
        let pool = std::env::var("COGNITO_USER_POOL_ID").expect("COGNITO_USER_POOL_ID is not set");
        let client = std::env::var("COGNITO_CLIENT_ID").expect("COGNITO_CLIENT_ID is not set");
        Auth::new(&pool, client, http, db)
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

    //the id of the Person whose account signs in as a sub. A sub with no account, such as one whose account was
    //deleted or whose signup didn't finish, is a 401
    pub async fn person_id(&self, sub: &str) -> Result<String, Refusal> {
        if let Some(id) = self.people.lock().map_err(internal)?.get(sub) {
            return Ok(id.clone());
        }
        let id = accounts::person_for_sub(&self.db, sub).await.map_err(internal)?.ok_or_else(expired)?;
        self.people.lock().map_err(internal)?.insert(sub.to_string(), id.clone());
        Ok(id)
    }

    //whether a person's account is an admin's. Read on every request, so taking admin away works immediately
    pub async fn is_admin(&self, person_id: &str) -> Result<bool, Refusal> {
        accounts::is_admin(&self.db, person_id).await.map_err(internal)
    }

    //the person a request's token belongs to
    pub async fn caller(&self, parts: &Parts) -> Result<String, Refusal> {
        let token = parts.headers.get(TOKEN_HEADER).and_then(|value| value.to_str().ok()).ok_or_else(expired)?;
        let sub = self.verify(token).await?;
        self.person_id(&sub).await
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

//an API's state, which knows how to check who's signed in
pub trait SignedIn {
    fn auth(&self) -> &Auth;
}

//the signed in person. Add it as a handler argument to require a valid token
pub struct AuthUser {
    pub person_id: String,
}

impl<S: SignedIn + Send + Sync> FromRequestParts<S> for AuthUser {
    type Rejection = Refusal;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Ok(AuthUser { person_id: state.auth().caller(parts).await? })
    }
}

//Option<AuthUser> for handlers anyone can call: None without a token, still refused for a bad one
impl<S: SignedIn + Send + Sync> OptionalFromRequestParts<S> for AuthUser {
    type Rejection = Refusal;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Option<Self>, Self::Rejection> {
        if !parts.headers.contains_key(TOKEN_HEADER) {
            return Ok(None);
        }
        <AuthUser as FromRequestParts<S>>::from_request_parts(parts, state).await.map(Some)
    }
}

//a signed in admin. Add it as a handler argument (or a route_layer) to require one
pub struct AdminUser {
    pub person_id: String,
}

impl<S: SignedIn + Send + Sync> FromRequestParts<S> for AdminUser {
    type Rejection = Refusal;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let person_id = state.auth().caller(parts).await?;
        match state.auth().is_admin(&person_id).await? {
            true => Ok(AdminUser { person_id }),
            false => Err((StatusCode::FORBIDDEN, "You don't have access to that.".to_string())),
        }
    }
}
