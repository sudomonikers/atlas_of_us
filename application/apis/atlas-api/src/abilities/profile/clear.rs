//Clearing everything the logged in user has entered in Abilities, in one go
use axum::{extract::State, http::StatusCode};
use neo4rs::query;

use crate::{operations::auth::AuthUser, state::AppState};

use crate::abilities::internal;

//clears their readings, impairments and conditions, where they stand on each ability, which those were all it came
//from, and the summary written from them. Their characteristics stay (see the characteristics domain)
pub async fn clear_me(State(state): State<AppState>, user: AuthUser) -> Result<StatusCode, (StatusCode, String)> {
    state.graph.run(query("
        MATCH (p:Person {id: $personId})
        REMOVE p.abilitiesSummary, p.abilitiesSummaryInput, p.abilitiesSummaryAt
        WITH p
        OPTIONAL MATCH (p)-[r:HAS_MEASUREMENT|HAS_IMPAIRMENT|HAS_CONDITION|HAS_ABILITY]->()
        DELETE r
    ")
        .param("personId", user.person_id.as_str())
    ).await.map_err(internal)?;
    atlas_shared::accounts::remove(&state.db, &user.person_id, &["abilitiesSummaryAskedAt", "abilitiesSummaryFailedAt"])
        .await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}
