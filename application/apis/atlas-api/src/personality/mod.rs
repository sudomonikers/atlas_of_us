//Personality: the model of the Big Five domains and their traits in atlas.rs, and a person's answers to the scenarios,
//their scoring into trait scores by atlas-jobs, contests and the report in profile/. See
//documentation/architecture/personality.md
pub mod atlas;
pub mod profile;

use axum::http::StatusCode;

pub use profile::{PersonPersonality, person_personality};

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}
