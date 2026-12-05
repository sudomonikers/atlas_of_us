//The abilities model: the anatomy and conditions, with one search across conditions and where impairments can be
mod anatomy;
pub(crate) mod conditions;
mod search;

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(anatomy::router())
        .merge(conditions::router())
        .merge(search::router())
}
