//API keys a person makes for their own agents, which call the MCP server at /mcp with one (documentation/architecture/mcp.md).
//A key is `atlas_sk_` and 40 letters and digits. It's given back once, when it's made: the atlas-api-keys table keeps
//a SHA-256 hash of it, which is how a call's key is found, and its first characters, to tell keys apart in the list.
//How many keys a person has is counted on their account, which keeps them to MAX_KEYS.
//Keys are made, listed and revoked with the app's own session, and open /mcp alone. Making one takes a subscription,
//which /mcp checks again on every call
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get},
};
use atlas_shared::store::{self, ACCOUNTS, API_KEYS, Item, condition_failed, n, now, s};
use rand::{RngExt, distr::Alphanumeric};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::operations::auth::AuthUser;
use crate::{operations::credits, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", delete(revoke))
}

pub const KEY_PREFIX: &str = "atlas_sk_";
const KEY_LENGTH: usize = 40; //random letters and digits after the prefix, about 238 bits
const SHOWN_LENGTH: usize = 13; //the prefix and four characters, kept to tell keys apart
const MAX_KEYS: i64 = 25;
const MAX_NAME: usize = 60;

type Refusal = (StatusCode, String);

fn internal(e: impl std::fmt::Display) -> Refusal {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn hash(key: &str) -> String {
    Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Serialize, Deserialize)]
pub struct ApiKey {
    id: String,
    name: String,
    prefix: String,
    created_at: String,
    last_used_at: Option<String>,
}

//the key's ApiKey, with the full key the person copies into their agent
#[derive(Serialize)]
pub struct NewKey {
    key: String,
    api_key: ApiKey,
}

#[derive(Deserialize)]
pub struct NewKeyPayload {
    name: String,
}

impl From<&Item> for ApiKey {
    fn from(key: &Item) -> Self {
        ApiKey {
            id: key.str("id").unwrap_or_default(),
            name: key.str("name").unwrap_or_default(),
            prefix: key.str("prefix").unwrap_or_default(),
            created_at: key.str("createdAt").unwrap_or_default(),
            last_used_at: key.str("lastUsedAt"),
        }
    }
}

//their keys, newest first
async fn keys_of(state: &AppState, person_id: &str) -> Result<Vec<Item>, Refusal> {
    store::query(&state.db, API_KEYS, Some("byPerson"), "#personId = :id", &[(":id", s(person_id))], true).await.map_err(internal)
}

//adds `by` to how many keys they have, only up to MAX_KEYS. False when they're at it
async fn count_keys(state: &AppState, person_id: &str, by: i64) -> Result<bool, Refusal> {
    let counted = state.db.update_item().table_name(ACCOUNTS).key("personId", s(person_id))
        .update_expression("ADD #apiKeys :by")
        .condition_expression("attribute_exists(personId) AND (attribute_not_exists(#apiKeys) OR #apiKeys < :max OR :by < :zero)")
        .expression_attribute_names("#apiKeys", "apiKeys")
        .expression_attribute_values(":by", n(by))
        .expression_attribute_values(":max", n(MAX_KEYS))
        .expression_attribute_values(":zero", n(0))
        .send().await;
    match counted {
        Ok(_) => Ok(true),
        Err(e) if condition_failed(&e) => Ok(false),
        Err(e) => Err(internal(store::error(e))),
    }
}

//their keys, newest first
async fn list(State(state): State<AppState>, user: AuthUser) -> Result<Json<Vec<ApiKey>>, Refusal> {
    Ok(Json(keys_of(&state, &user.person_id).await?.iter().map(ApiKey::from).collect()))
}

//makes a key with the name they gave it, and gives back the key itself, the one time it's seen
async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<NewKeyPayload>,
) -> Result<Json<NewKey>, Refusal> {
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err((StatusCode::BAD_REQUEST, format!("Give the key a name of up to {MAX_NAME} characters.")));
    }
    if !credits::subscribed(&state, &user.person_id).await? {
        return Err((StatusCode::PAYMENT_REQUIRED, credits::AGENTS_NEED_SUBSCRIPTION.to_string()));
    }
    if !count_keys(&state, &user.person_id, 1).await? {
        return Err((
            StatusCode::CONFLICT,
            format!("You have {MAX_KEYS} keys, the most there can be. Revoke one you don't use to make another."),
        ));
    }
    let random: String = rand::rng().sample_iter(Alphanumeric).take(KEY_LENGTH).map(char::from).collect();
    let key = format!("{KEY_PREFIX}{random}");
    let api_key = ApiKey {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_string(),
        prefix: key[..SHOWN_LENGTH].to_string(),
        created_at: now(),
        last_used_at: None,
    };
    let made = state.db.put_item().table_name(API_KEYS)
        .item("hash", s(hash(&key)))
        .item("id", s(api_key.id.as_str()))
        .item("personId", s(user.person_id.as_str()))
        .item("name", s(api_key.name.as_str()))
        .item("prefix", s(api_key.prefix.as_str()))
        .item("createdAt", s(api_key.created_at.as_str()))
        .send().await;
    if let Err(e) = made {
        count_keys(&state, &user.person_id, -1).await?;
        return Err(internal(store::error(e)));
    }
    Ok(Json(NewKey { key, api_key }))
}

//revokes one of their keys: it goes, and the next call with it is refused
async fn revoke(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<StatusCode, Refusal> {
    let keys = keys_of(&state, &user.person_id).await?;
    let hash = keys.iter().find(|k| k.str("id").as_deref() == Some(id.as_str())).and_then(|k| k.str("hash"))
        .ok_or_else(|| (StatusCode::NOT_FOUND, "That key doesn't exist.".to_string()))?;
    let removed = state.db.delete_item().table_name(API_KEYS).key("hash", s(hash))
        .condition_expression("attribute_exists(#hash)")
        .expression_attribute_names("#hash", "hash")
        .send().await;
    match removed {
        Ok(_) => count_keys(&state, &user.person_id, -1).await.map(|_| StatusCode::NO_CONTENT),
        Err(e) if condition_failed(&e) => Err((StatusCode::NOT_FOUND, "That key doesn't exist.".to_string())),
        Err(e) => Err(internal(store::error(e))),
    }
}

//the Person a key belongs to and the key's id, noting that it was used. An unknown or revoked key is a 401
pub async fn person_for_key(state: &AppState, key: &str) -> Result<(String, String), Refusal> {
    let refused = || (StatusCode::UNAUTHORIZED, "That API key isn't valid. Make a new one on the Credits page.".to_string());
    let used = state.db.update_item().table_name(API_KEYS).key("hash", s(hash(key)))
        .update_expression("SET #lastUsedAt = :now")
        .condition_expression("attribute_exists(#hash)")
        .expression_attribute_names("#lastUsedAt", "lastUsedAt")
        .expression_attribute_names("#hash", "hash")
        .expression_attribute_values(":now", s(now()))
        .return_values(aws_sdk_dynamodb::types::ReturnValue::AllNew)
        .send().await;
    let key = match used {
        Ok(used) => Item(used.attributes.unwrap_or_default()),
        Err(e) if condition_failed(&e) => return Err(refused()),
        Err(e) => return Err(internal(store::error(e))),
    };
    Ok((key.str("personId").ok_or_else(refused)?, key.str("id").ok_or_else(refused)?))
}
