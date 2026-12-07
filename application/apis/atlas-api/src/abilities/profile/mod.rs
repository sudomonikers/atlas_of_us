//A person's abilities: where they stand on each (standing.rs), worked out from the readings they record
//(readings.rs) and compared with people of their sex (see the characteristics domain) and age, with their impairments
//and conditions beside them, Atlas's summary of them all, and clearing everything they've entered (clear.rs)
mod clear;
mod conditions;
mod impairments;
mod readings;
pub(crate) mod standing;
pub(crate) mod summary;

pub use standing::{person_abilities, person_conditions_and_impairments, ConditionOrImpairment, PersonAbility, ABILITY_NEEDS_BODY};
pub use summary::person_summary;

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me", axum::routing::delete(clear::clear_me))
        .merge(standing::router())
        .merge(readings::router())
        .merge(impairments::router())
        .merge(conditions::router())
        .merge(summary::router())
}
