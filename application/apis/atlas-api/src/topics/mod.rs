//Topics Graph: Topic nodes that INCLUDE Idea nodes (concept | claim | norm | value), each Topic with 6 Bloom levels
//linked by HAS_LEVEL. The model is in atlas.rs, a person's levels and evidence in profile.rs, and the instruments that
//test what someone knows in quiz.rs and collections.rs. How topics are searched for, asked for and filled is described
//in documentation/architecture/topics.md
pub mod atlas;
pub mod collections;
pub mod profile;
pub mod quiz;

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

pub use profile::{PersonTopic, person_topics, set_person_level};

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn not_found() -> (StatusCode, String) {
    (StatusCode::NOT_FOUND, "That topic doesn't exist.".to_string())
}

#[derive(Serialize, Deserialize)]
pub struct TopicRef {
    id: String,
    name: String,
    status: String,
}
