//Operations: running the Atlas, the operational records kept in DynamoDB (atlas_shared::store). Signing in and the
//session (auth), a person's settings in the app, their agent keys, credits and what they've bought, feedback, and the
//admin pages. Signing in is at /api/auth, which every site sends to atlas-api; the rest is at /api/operations. See
//documentation/architecture/ADRs/hub_and_spokes.md
pub mod admin;
pub mod auth;
pub mod credits;
pub mod feedback;
pub mod keys;
pub mod settings;

use axum::Router;

use crate::state::AppState;

pub fn router(state: AppState) -> Router<AppState> {
    Router::new()
        .nest("/settings", settings::router())
        .nest("/keys", keys::router())
        .nest("/credits", credits::router())
        .nest("/feedback", feedback::router())
        .nest("/admin", admin::router(state))
}
