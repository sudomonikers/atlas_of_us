//Characteristics Graph: facts about a person that are one of a few choices rather than a number, such as their sex,
//which hand they use, their eye color or their blood type. Each is a Characteristic, and a person's answer is
//HAS_CHARACTERISTIC. Their sex decides who their readings in Abilities are compared with, so changing it works out their
//abilities again. See documentation/architecture/characteristics.md
pub mod profile;

use atlas_shared::graph::Graph;
use axum::http::StatusCode;
use neo4rs::query;
use serde::{Deserialize, Serialize};

//the characteristic that decides who a person's readings are compared with in Abilities
pub const SEX: &str = "Sex";

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn bad(message: &str) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.to_string())
}

//a characteristic someone has answered, as their profile shows it
#[derive(Serialize, Deserialize)]
pub struct PersonCharacteristic {
    name: String,
    value: String,
}

//the characteristics someone has answered, in the order they're asked
pub async fn person_characteristics(graph: &Graph, person_id: &str) -> Result<Vec<PersonCharacteristic>, (StatusCode, String)> {
    let mut rows = graph.execute(query("
        MATCH (:Person {id: $personId})-[h:HAS_CHARACTERISTIC]->(c:Characteristic)
        RETURN c.name AS name, h.value AS value ORDER BY c.order
    ").param("personId", person_id)).await.map_err(internal)?;
    let mut answered = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        answered.push(row.to::<PersonCharacteristic>().map_err(internal)?);
    }
    Ok(answered)
}
