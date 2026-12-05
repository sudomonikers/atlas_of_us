//Skills Graph: Skill nodes with 5 Dreyfus levels linked by HAS_LEVEL / NEXT_LEVEL. The model is in atlas.rs, and a
//person's levels, evidence, feelings, goals, practice and timeline in profile/. How skills are searched for, asked for
//and filled is described in documentation/architecture/skills.md
pub mod atlas;
pub mod profile;

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

pub use profile::{PersonSkill, person_skills, set_person_level};

//a Cypher predicate that `level` is the highest level `person` has achieved in `skill`: their level in it now. They have
//an ACHIEVED to each level they've reached, and are taken to have every level below the highest
fn current(person: &str, level: &str, skill: &str) -> String {
    format!("NOT EXISTS {{ ({person})-[:ACHIEVED]->(higher:DreyfusLevel)<-[:HAS_LEVEL]-({skill}) WHERE higher.rank > {level}.rank }}")
}

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn not_found() -> (StatusCode, String) {
    (StatusCode::NOT_FOUND, "That skill doesn't exist.".to_string())
}

#[derive(Serialize, Deserialize)]
pub struct SkillRef {
    id: String,
    name: String,
    status: String,
}
