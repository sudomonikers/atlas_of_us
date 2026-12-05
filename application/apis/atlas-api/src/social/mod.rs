//the people in a person's life and how they know them: friends, family and the people they work with, and where each
//has worked. Everyone is a Person, one node however many people know them. Someone without an account is a stub that
//holds what was imported about them, with their emails, phones and LinkedIn profile on its Person, until they
//make an account with one of those and set it themselves. A person's people are seen by them alone. See
//documentation/architecture/social.md
pub mod import;
pub mod people;

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(people::router())
        .nest("/import", import::router())
}
