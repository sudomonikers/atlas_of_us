//API keys a person makes for their own agents, which call the MCP server at /mcp with one (documentation/architecture/mcp.md).
//A key is `atlas_sk_` and 40 letters and digits. It's given back once, when it's made: its ApiKey keeps a SHA-256 hash
//of it, which is how a call's key is found, and its first characters, to tell keys apart in the list.
//Keys are made, listed and revoked with the app's own session, and open /mcp alone. Making one takes a subscription,
//which /mcp checks again on every call
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use neo4rs::query;
use rand::{RngExt, distr::Alphanumeric};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::AuthUser;
use crate::{credits, state::AppState};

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

const KEY_COLUMNS: &str = "k.id AS id, k.name AS name, k.prefix AS prefix, toString(k.createdAt) AS created_at,
                           toString(k.lastUsedAt) AS last_used_at";

//their keys, newest first
pub async fn list(State(state): State<AppState>, user: AuthUser) -> Result<Json<Vec<ApiKey>>, Refusal> {
    let mut rows = state.graph.execute(query(&format!("
        MATCH (:Person {{id: $id}})-[:HAS_API_KEY]->(k:ApiKey)
        RETURN {KEY_COLUMNS}
        ORDER BY k.createdAt DESC
    ")).param("id", user.person_id)).await.map_err(internal)?;
    let mut keys = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        keys.push(row.to::<ApiKey>().map_err(internal)?);
    }
    Ok(Json(keys))
}

//makes a key with the name they gave it, and gives back the key itself, the one time it's seen
pub async fn create(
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
    let random: String = rand::rng().sample_iter(Alphanumeric).take(KEY_LENGTH).map(char::from).collect();
    let key = format!("{KEY_PREFIX}{random}");

    //the count and the create are one query, so two at once can't pass the limit together
    let mut rows = state.graph.execute(query(&format!("
        MATCH (p:Person {{id: $id}})
        OPTIONAL MATCH (p)-[:HAS_API_KEY]->(existing:ApiKey)
        WITH p, count(existing) AS keys
        WHERE keys < $max
        CREATE (p)-[:HAS_API_KEY]->(k:ApiKey {{id: randomUUID(), hash: $hash, name: $name, prefix: $prefix, createdAt: datetime()}})
        RETURN {KEY_COLUMNS}
    "))
        .param("id", user.person_id)
        .param("max", MAX_KEYS)
        .param("hash", hash(&key))
        .param("name", name)
        .param("prefix", &key[..SHOWN_LENGTH])
    ).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| (
        StatusCode::CONFLICT,
        format!("You have {MAX_KEYS} keys, the most there can be. Revoke one you don't use to make another."),
    ))?;
    Ok(Json(NewKey { key, api_key: row.to::<ApiKey>().map_err(internal)? }))
}

//revokes one of their keys: its ApiKey goes, and the next call with it is refused
pub async fn revoke(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<StatusCode, Refusal> {
    let mut rows = state.graph.execute(query("
        MATCH (:Person {id: $personId})-[:HAS_API_KEY]->(k:ApiKey {id: $id})
        DETACH DELETE k
        RETURN count(*) AS revoked
    ").param("personId", user.person_id).param("id", id)).await.map_err(internal)?;
    let revoked: i64 = match rows.next().await.map_err(internal)? {
        Some(row) => row.get("revoked").map_err(internal)?,
        None => 0,
    };
    match revoked {
        0 => Err((StatusCode::NOT_FOUND, "That key doesn't exist.".to_string())),
        _ => Ok(StatusCode::NO_CONTENT),
    }
}

//the Person a key belongs to and the key's id, noting that it was used. An unknown or revoked key is a 401
pub async fn person_for_key(state: &AppState, key: &str) -> Result<(String, String), Refusal> {
    let mut rows = state.graph.execute(query("
        MATCH (p:Person)-[:HAS_API_KEY]->(k:ApiKey {hash: $hash})
        SET k.lastUsedAt = datetime()
        RETURN p.id AS person_id, k.id AS key_id
    ").param("hash", hash(key))).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?
        .ok_or_else(|| (StatusCode::UNAUTHORIZED, "That API key isn't valid. Make a new one on the Credits page.".to_string()))?;
    Ok((row.get("person_id").map_err(internal)?, row.get("key_id").map_err(internal)?))
}
