//The logged in user's characteristics: every characteristic, in the order they're asked, with their answer to each
use std::collections::HashMap;

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use neo4rs::query;
use serde::{Deserialize, Serialize};

use crate::{abilities::profile::standing, operations::auth::AuthUser, state::AppState};

use super::{SEX, bad, internal};

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(get_characteristics).put(set_characteristics).delete(clear_characteristics))
}

//a characteristic, with the logged in user's answer
#[derive(Serialize, Deserialize)]
pub struct Characteristic {
    id: String,
    name: String,
    question: String, //what Atlas asks
    description: String, //what it is, and what the Atlas does with it
    choices: Vec<String>,
    value: Option<String>, //one of the choices, or None when they haven't said
    everyone: Vec<i64>, //how many people in the Atlas gave each choice, in the order of choices, the user among them
}

//every characteristic, with the user's answer to each and how everyone answered
#[derive(Serialize, Deserialize)]
pub struct Answers {
    characteristics: Vec<Characteristic>, //in the order they're asked
}

async fn load(state: &AppState, person_id: &str) -> Result<Answers, (StatusCode, String)> {
    let mut rows = state.graph.execute(query("
        MATCH (p:Person {id: $personId})
        RETURN COLLECT {
                   MATCH (c:Characteristic)
                   OPTIONAL MATCH (p)-[h:HAS_CHARACTERISTIC]->(c)
                   RETURN {id: c.id, name: c.name, question: c.question, description: c.description,
                           choices: c.choices, value: h.value,
                           everyone: [choice IN c.choices | COUNT { (:Person)-[x:HAS_CHARACTERISTIC]->(c) WHERE x.value = choice }]}
                   ORDER BY c.order
               } AS characteristics
    ").param("personId", person_id)).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| (StatusCode::NOT_FOUND, "That person doesn't exist.".to_string()))?;
    row.to::<Answers>().map_err(internal)
}

//the logged in user's characteristics
pub async fn get_characteristics(State(state): State<AppState>, user: AuthUser) -> Result<Json<Answers>, (StatusCode, String)> {
    Ok(Json(load(&state, &user.person_id).await?))
}

//what to change: the characteristics sent, by id, each to one of its choices, or to null to take the answer back. The
//rest stay as they are
#[derive(Deserialize)]
pub struct Change {
    characteristics: HashMap<String, Option<String>>,
}

//what changed, and their abilities when that moved them
#[derive(Serialize)]
pub struct Changed {
    characteristics: Vec<Characteristic>,
    abilities: Option<Vec<standing::Ability>>,
}

//changes the logged in user's characteristics. Their sex decides who their readings in Abilities are compared with, so
//changing it moves every reading's percentile, and so their abilities, which are worked out again and come back; the
//others move nothing else
pub async fn set_characteristics(State(state): State<AppState>, user: AuthUser, Json(req): Json<Change>) -> Result<Json<Changed>, (StatusCode, String)> {
    let known = load(&state, &user.person_id).await?.characteristics;
    let mut rescore = false;
    for (id, value) in &req.characteristics {
        let c = known.iter().find(|c| &c.id == id).ok_or_else(|| bad("That characteristic doesn't exist."))?;
        if value.as_ref().is_some_and(|v| !c.choices.contains(v)) {
            return Err(bad(&format!("Pick one of the choices for {}.", c.name.to_lowercase())));
        }
        rescore |= c.name == SEX && c.value != *value;
    }

    for (id, value) in req.characteristics {
        state.graph.run(query("
            MATCH (p:Person {id: $personId}), (c:Characteristic {id: $id})
            OPTIONAL MATCH (p)-[old:HAS_CHARACTERISTIC]->(c)
            DELETE old
            WITH p, c
            WHERE $value IS NOT NULL
            CREATE (p)-[:HAS_CHARACTERISTIC {value: $value, setAt: datetime()}]->(c)
        ")
            .param("personId", user.person_id.as_str())
            .param("id", id)
            .param("value", value)
        ).await.map_err(internal)?;
    }

    let abilities = if rescore { Some(standing::refresh(&state, &user.person_id).await?) } else { None };
    Ok(Json(Changed { characteristics: load(&state, &user.person_id).await?.characteristics, abilities }))
}

//takes back every answer the logged in user has given. Their sex goes with them, so their abilities are worked out
//again, compared with everyone their age
pub async fn clear_characteristics(State(state): State<AppState>, user: AuthUser) -> Result<StatusCode, (StatusCode, String)> {
    state.graph.run(query("
        MATCH (p:Person {id: $personId})-[h:HAS_CHARACTERISTIC]->(:Characteristic)
        DELETE h
    ")
        .param("personId", user.person_id.as_str())
    ).await.map_err(internal)?;
    standing::refresh(&state, &user.person_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
