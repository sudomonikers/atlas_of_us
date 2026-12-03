//how the data API says no: a status and a message written for the developer reading it, as {"error": "..."}
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

pub struct Failure(pub StatusCode, pub String);

pub type Answer<T> = Result<Json<T>, Failure>;

impl Failure {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Failure(status, message.into())
    }

    pub fn not_found(what: &str) -> Self {
        Failure(StatusCode::NOT_FOUND, format!("There's no {what} with that id."))
    }
}

//anything that went wrong on our side, logged, with a message that gives nothing away
pub fn internal(e: impl std::fmt::Display) -> Failure {
    tracing::error!("{e}");
    Failure(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}
