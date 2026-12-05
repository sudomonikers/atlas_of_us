//Feedback: what users tell us about the app, each an item in the atlas-feedback table with the Person who wrote it
use axum::{Json, Router, extract::State, http::StatusCode, routing::post};
use atlas_shared::store::{self, FEEDBACK, now, s};
use serde::Deserialize;

use crate::{operations::auth::AuthUser, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new().route("/", post(submit_feedback))
}

#[derive(Deserialize)]
pub struct FeedbackPayload {
    description: String,
    url: String, //the page the user was on when they opened the form
}

//saves the logged in user's feedback
pub async fn submit_feedback(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<FeedbackPayload>,
) -> Result<StatusCode, (StatusCode, String)> {
    let internal = |e: &dyn std::fmt::Display| {
        tracing::error!("{e}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
    };
    let description = body.description.trim().to_string();
    if description.is_empty() || description.chars().count() > 5000 {
        return Err((StatusCode::BAD_REQUEST, "Feedback needs to be between 1 and 5000 characters.".to_string()));
    }

    state.db.put_item().table_name(FEEDBACK)
        .item("id", s(uuid::Uuid::new_v4().to_string()))
        .item("personId", s(user.person_id))
        .item("description", s(description))
        .item("url", s(body.url.chars().take(2000).collect::<String>()))
        .item("submittedAt", s(now()))
        .send().await.map_err(|e| internal(&store::error(e)))?;
    Ok(StatusCode::NO_CONTENT) //the ui reads a body on anything but 204
}
