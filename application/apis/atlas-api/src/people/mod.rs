//People's profiles: what a person shares about themselves at /u/{username} (shared.rs), the graph of everything
//they're linked to (graph.rs), the overall summary of them (overall.rs), and the photos they upload of themselves (photos.rs)
mod graph;
pub mod overall;
pub mod photos;
pub mod shared;

use axum::{Router, http::StatusCode};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().merge(shared::router())
}

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}
