//the conditions a person has: each with how severe it is, whether a professional diagnosed it, and whether it's
//managed. Only the person who noted a condition sees that they have it. The conditions themselves are in
//atlas/conditions.rs
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::put,
};
use neo4rs::query;
use serde::Deserialize;

use crate::{
    abilities::{atlas::conditions::SEVERITIES, bad, internal},
    operations::auth::AuthUser,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/conditions/{id}", put(set_mine).delete(clear_mine))
}

#[derive(Deserialize)]
struct MineRequest {
    severity: Option<String>,
    diagnosed: bool,
    managed: bool,
}

//notes that the logged in user has a condition, or changes what they've said about it
async fn set_mine(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>, Json(req): Json<MineRequest>) -> Result<StatusCode, (StatusCode, String)> {
    if req.severity.as_deref().is_some_and(|s| !SEVERITIES.contains(&s)) {
        return Err(bad("Pick mild, moderate or severe."));
    }
    let mut rows = state.graph.execute(query("
        MATCH (p:Person {id: $personId}), (c:Condition {id: $id})
        MERGE (p)-[h:HAS_CONDITION]->(c)
        SET h.severity = $severity, h.diagnosed = $diagnosed, h.managed = $managed, h.updatedAt = datetime()
        RETURN count(h) AS set
    ")
        .param("personId", user.person_id.as_str())
        .param("id", id.as_str())
        .param("severity", req.severity)
        .param("diagnosed", req.diagnosed)
        .param("managed", req.managed)
    ).await.map_err(internal)?;
    let set: i64 = rows.next().await.map_err(internal)?.map(|r| r.get("set")).transpose().map_err(internal)?.unwrap_or(0);
    if set == 0 {
        return Err((StatusCode::NOT_FOUND, "That condition doesn't exist.".to_string()));
    }
    Ok(StatusCode::NO_CONTENT)
}

//removes one of the logged in user's conditions
async fn clear_mine(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<StatusCode, (StatusCode, String)> {
    state.graph.run(query("
        MATCH (:Person {id: $personId})-[h:HAS_CONDITION]->(:Condition {id: $id})
        DELETE h
    ").param("personId", user.person_id.as_str()).param("id", id.as_str())).await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}
