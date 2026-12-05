//A person's personality: their answers to the scenarios, scoring them into trait scores with atlas-jobs, contesting
//the evidence scoring found, the report, and the traits their conditions and impairments can affect
pub mod report;
pub mod scenarios;

use axum::Router;

use crate::state::AppState;

pub use scenarios::{PersonPersonality, person_personality};

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(scenarios::router())
        .merge(report::router())
}
