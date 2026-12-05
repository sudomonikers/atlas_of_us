//the readings a person records of a measurement, each worked into where they stand on every ability. Recording and
//comparing a reading with its norms is the measurement's (../measurements)
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, post},
};
use neo4rs::query;
use serde::{Deserialize, Serialize};

use crate::{
    abilities::internal,
    abilities::measurements::{Reading, record, renorm},
    operations::auth::AuthUser,
    state::AppState,
};

use super::standing;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/measurements/{id}/readings", post(add_reading))
        .route("/readings/{id}", delete(delete_reading))
}

#[derive(Deserialize)]
struct ReadingRequest {
    value: f64,
    measured_on: String, //YYYY-MM-DD
}

//a reading just recorded, with where the person now stands on every ability, since it may show one
#[derive(Serialize)]
pub struct Recorded {
    reading: Reading,
    abilities: Vec<standing::Ability>,
}

//records a reading of a measurement for the logged in user, and returns it with its percentile and their abilities
async fn add_reading(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>, Json(req): Json<ReadingRequest>) -> Result<(StatusCode, Json<Recorded>), (StatusCode, String)> {
    let (reading, abilities) = record(&state, &user.person_id, &id, req.value, req.measured_on.trim(), &[]).await?;
    Ok((StatusCode::CREATED, Json(Recorded { reading, abilities })))
}


//removes one of the logged in user's readings, working out the norms again for a test compared with Atlas users, and
//returns where they now stand on every ability
async fn delete_reading(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Vec<standing::Ability>>, (StatusCode, String)> {
    let mut rows = state.graph.execute(query("
        MATCH (:Person {id: $personId})-[r:HAS_MEASUREMENT {id: $id}]->(m:Measurement)
        DELETE r
        RETURN m.id AS measurement, coalesce(m.atlasNorms, false) AS atlas_norms
    ").param("personId", user.person_id.as_str()).param("id", id.as_str())).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "That reading doesn't exist.".to_string()))?;
    drop(rows); //the stream holds its pooled connection until it's dropped, and the next query needs one
    if row.get::<bool>("atlas_norms").map_err(internal)? {
        renorm(&state, &row.get::<String>("measurement").map_err(internal)?).await?;
    }
    Ok(Json(standing::refresh(&state, &user.person_id).await?))
}
