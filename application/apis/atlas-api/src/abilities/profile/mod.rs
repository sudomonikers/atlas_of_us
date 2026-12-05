//A person's abilities: where they stand on each (standing.rs), worked out from the readings they record
//(readings.rs) and the characteristics they set (me.rs), with their impairments and conditions beside them, and Atlas's
//summary of them all
mod conditions;
mod impairments;
pub(crate) mod me;
mod readings;
pub(crate) mod standing;
pub(crate) mod summary;

pub use standing::{person_abilities, person_conditions_and_impairments, ConditionOrImpairment, PersonAbility, ABILITY_NEEDS_BODY};
pub use summary::person_summary;

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me", axum::routing::get(me::get_me).put(me::set_me).delete(me::clear_me))
        .merge(standing::router())
        .merge(readings::router())
        .merge(impairments::router())
        .merge(conditions::router())
        .merge(summary::router())
}
