//Abilities Graph: abilities, measurements with their norms, body functions, the anatomy, and conditions. The model is in
//atlas/, the measurements and how a reading compares with its norms in measurements/, and where a person stands on
//each ability, worked out from their readings, with their impairments, conditions and summary, in profile/. Who a
//reading is compared with comes from the person's sex, in the Characteristics graph. See
//documentation/architecture/abilities.md
pub mod atlas;
pub mod measurements;
pub mod profile;

use axum::http::StatusCode;

pub use profile::{ABILITY_NEEDS_BODY, ConditionOrImpairment, PersonAbility, person_abilities, person_conditions_and_impairments, person_summary};

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn bad(message: &str) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.to_string())
}
