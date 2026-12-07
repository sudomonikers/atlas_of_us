//The HTTP routes by the part of the Atlas each is about (documentation/architecture/ADRs/hub_and_spokes.md). The code
//lives by domain, each domain giving its parts' routes, and these put them together: /api/atlas for the model,
///api/profile for one person, and /api/instrument for how people are measured. Running the Atlas is operations
use axum::{Router, routing::put};

use crate::{abilities, characteristics, evidence, occupations, operations::auth::set_public, people, personality, resume, skills, social, state::AppState, topics};

//the model of what any person can be
pub fn atlas() -> Router<AppState> {
    Router::new()
        .nest("/skills", skills::atlas::router())
        .nest("/topics", topics::atlas::router())
        .nest("/abilities", abilities::atlas::router())
        .nest("/personality", personality::atlas::router())
        .nest("/occupations", occupations::atlas::router())
}

//what is known about one person
pub fn profile() -> Router<AppState> {
    Router::new()
        .nest("/skills", skills::profile::router())
        .nest("/topics", topics::profile::router())
        .nest("/abilities", abilities::profile::router())
        .nest("/characteristics", characteristics::profile::router())
        .nest("/personality", personality::profile::router())
        .nest("/occupations", occupations::profile::router())
        .nest("/social", social::router())
        .nest("/resume", resume::router())
        .nest("/evidence", evidence::router())
        .nest("/overall", people::overall::router())
        .nest("/people", people::router())
        .nest("/photos", people::photos::router())
        .route("/public", put(set_public))
}

//how the Atlas measures people
pub fn instrument() -> Router<AppState> {
    Router::new()
        .nest("/quiz", topics::quiz::router())
        .nest("/collections", topics::collections::router())
        .nest("/measurements", abilities::measurements::router())
}
