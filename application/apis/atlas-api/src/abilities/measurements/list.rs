//the measurements, each with the logged in user's readings and where each sits among people of their sex and age
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};

use super::{Ages, Measurement, Measurements, date, reading, rows};
use crate::{operations::auth::AuthUser, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(measurements))
}

//every measurement, with the logged in user's readings and where each sits
async fn measurements(State(state): State<AppState>, user: AuthUser) -> Result<Json<Measurements>, (StatusCode, String)> {
    let rows = rows(&state, &user.person_id, None).await?;
    let measurements = rows.into_iter().map(|row| {
        let birthday = row.birthday.as_deref().and_then(date);
        let sex = row.sex.as_deref();
        let ages = row.norms.iter().map(|n| n.age_from).min().map(|from| Ages {
            from,
            to: row.norms.iter().map(|n| n.age_to).max_by_key(|to| to.unwrap_or(i64::MAX)).flatten(),
        });
        Measurement {
            readings: row.readings.into_iter().map(|r| reading(r, &row.norms, sex, birthday)).collect(),
            id: row.id,
            name: row.name,
            unit: row.unit,
            better: row.better,
            group: row.group,
            description: row.description,
            min: row.min,
            max: row.max,
            abilities: row.abilities,
            parts: row.parts,
            test: row.test,
            timer: row.timer,
            protocol: row.protocol,
            source: row.source,
            atlas_norms: row.atlas_norms,
            confidence: row.confidence,
            ages,
        }
    }).collect();
    Ok(Json(Measurements { measurements }))
}
