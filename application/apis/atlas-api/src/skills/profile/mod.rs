//A person's skills: the level they've reached in each and the evidence for it, how they feel about them, their goals,
//their practice, their timeline, and the skills their personality fits
pub(crate) mod achievement;
mod feelings;
pub(crate) mod goals;
mod personality_fits;
pub(crate) mod practice;
pub(crate) mod timeline;

use axum::Router;

use crate::state::AppState;

use super::{SkillRef, current, internal, not_found};
pub use achievement::{PersonSkill, person_skills, set_person_level};

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(achievement::router())
        .merge(feelings::router())
        .merge(goals::router())
        .merge(personality_fits::router())
        .merge(practice::router())
        .merge(timeline::router())
}
