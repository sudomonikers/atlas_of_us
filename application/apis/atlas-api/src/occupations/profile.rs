//The occupations closest to a person, ranked by how far they are from what each takes, worked out in one query when
//asked for (atlas.rs has how a requirement is scored). See documentation/architecture/occupations.md
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use neo4rs::query;
use serde::{Deserialize, Serialize};

use crate::{
    occupations::atlas::{IMPORTANT, ON, internal, not_found, scored_requirements},
    operations::auth::AuthUser,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/closest", get(closest))
}

#[derive(Serialize, Deserialize)]
pub struct Close {
    id: String,
    title: String,
    description: String,
    closeness: f64, //0 to 1
    coverage: f64,  //the share of the occupation's weight that's measured, 0 to 1
    met: i64,       //requirements they meet
    requirements: i64,
}

#[derive(Serialize)]
pub struct Closest {
    //what the person has given that the comparison can use: the topics and skills they're on, and whether their
    //abilities and personality have been measured
    topics: i64,
    skills: i64,
    abilities: bool,
    personality: bool,
    occupations: Vec<Close>,
}

//how many of the closest come at once
const CLOSEST: i64 = 40;

//every occupation, closest to the logged in user first
pub(crate) async fn closest(State(state): State<AppState>, user: AuthUser) -> Result<Json<Closest>, (StatusCode, String)> {
    let mut rows = state.graph.execute(query("
        MATCH (p:Person {id: $personId})
        RETURN COUNT { (p)-[:ENGAGES_TOPIC]->() } AS topics,
               COUNT { MATCH (p)-[:ACHIEVED]->(:DreyfusLevel)<-[:HAS_LEVEL]-(s:Skill) RETURN DISTINCT s } AS skills,
               EXISTS { (p)-[:HAS_ABILITY]->() } AS abilities,
               EXISTS { (p)-[:HAS_PERSONALITY_TRAIT]->() } AS personality
    ").param("personId", user.person_id.as_str())).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(not_found)?;
    let (topics, skills): (i64, i64) = (row.get("topics").map_err(internal)?, row.get("skills").map_err(internal)?);
    let (abilities, personality): (bool, bool) = (row.get("abilities").map_err(internal)?, row.get("personality").map_err(internal)?);
    drop(rows);
    if topics == 0 && skills == 0 && !abilities && !personality {
        return Ok(Json(Closest { topics, skills, abilities, personality, occupations: Vec::new() }));
    }

    let mut rows = state.graph.execute(query(&format!("
        MATCH (p:Person {{id: $personId}})
        WITH p, {ON}
        MATCH (o:Occupation {{status: 'ready'}})
        CALL (p, o, onTopics, onSkills) {{ {requirements} }}
        WITH o, sum(weight) AS total,
             sum(CASE WHEN score IS NULL THEN 0.0 ELSE weight END) AS measured,
             sum(coalesce(score, 0.0) * weight) AS points,
             count(CASE WHEN score >= 1.0 THEN 1 END) AS met, count(*) AS requirements
        WHERE measured > 0
        RETURN o.id AS id, o.title AS title, o.description AS description, points / measured AS closeness,
               measured / total AS coverage, met, requirements
        ORDER BY closeness DESC, coverage DESC, title
        LIMIT $limit
    ", requirements = scored_requirements()))
        .param("personId", user.person_id.as_str())
        .param("important", IMPORTANT)
        .param("limit", CLOSEST)
    ).await.map_err(internal)?;
    let mut occupations = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        occupations.push(row.to::<Close>().map_err(internal)?);
    }
    Ok(Json(Closest { topics, skills, abilities, personality, occupations }))
}

