//Photos a person uploads of themselves, as (:Person)-[:HAS_PHOTO]->(:Photo). Files go straight from the browser to the
//evidence bucket under photos/<personId>/<photoId> through presigned urls. Every photo starts unreviewed and PhotoAdded
//is published, so a review pipeline can react to it and set its status to approved or rejected, with a reason. Their
//profile shows them (person_photos)
use std::time::Duration;

use atlas_shared::events;
use aws_sdk_s3::{error::DisplayErrorContext, presigning::PresigningConfig};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, post},
};
use neo4rs::query;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{operations::auth::AuthUser, state::AppState};

use super::internal;

const MAX_PHOTOS: i64 = 20;
const MAX_BYTES: i64 = 10 * 1024 * 1024;
const TYPES: [&str; 4] = ["image/jpeg", "image/png", "image/webp", "image/gif"];
const UPLOAD_URL_TTL: Duration = Duration::from_secs(10 * 60);
const VIEW_URL_TTL: Duration = Duration::from_secs(60 * 60);

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", post(add_photo))
        .route("/uploads", post(start_upload))
        .route("/{id}", delete(remove_photo))
}

fn bad(message: &str) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.to_string())
}

fn bucket(state: &AppState) -> Result<&str, (StatusCode, String)> {
    state.evidence_bucket.as_deref().ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Photo uploads aren't set up yet.".to_string()))
}

fn too_big() -> (StatusCode, String) {
    bad(&format!("Photos can be up to {} MB.", MAX_BYTES / 1024 / 1024))
}

//a photo, with a short-lived url to show it
#[derive(Serialize)]
pub struct Photo {
    id: String,
    url: String,
    status: String, //unreviewed, approved or rejected
    reason: Option<String>, //why it was rejected
    created_at: String,
}

#[derive(Deserialize)]
struct Row {
    id: String,
    key: String,
    status: String,
    reason: Option<String>,
    created_at: String,
}

const PHOTO: &str = "{id: ph.id, key: ph.key, status: ph.status, reason: ph.reason, created_at: toString(ph.createdAt)}";

async fn view(state: &AppState, row: Row) -> Result<Photo, (StatusCode, String)> {
    let url = state.evidence_s3.get_object()
        .bucket(bucket(state)?)
        .key(&row.key)
        .presigned(PresigningConfig::expires_in(VIEW_URL_TTL).map_err(internal)?)
        .await
        .map_err(|e| internal(DisplayErrorContext(e)))?;
    Ok(Photo { id: row.id, url: url.uri().to_string(), status: row.status, reason: row.reason, created_at: row.created_at })
}

//someone's photos, newest first, for their profile
pub async fn person_photos(state: &AppState, person_id: &str) -> Result<Vec<Photo>, (StatusCode, String)> {
    let mut rows = state.graph.execute(query(&format!("
        MATCH (:Person {{id: $personId}})-[:HAS_PHOTO]->(ph:Photo)
        RETURN {PHOTO} AS photo ORDER BY ph.createdAt DESC
    ")).param("personId", person_id)).await.map_err(internal)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        found.push(row.get::<Row>("photo").map_err(internal)?);
    }
    drop(rows);
    let mut photos = Vec::new();
    for row in found {
        photos.push(view(state, row).await?);
    }
    Ok(photos)
}

async fn check_room(state: &AppState, person_id: &str) -> Result<(), (StatusCode, String)> {
    let mut rows = state.graph.execute(query("
        MATCH (p:Person {id: $personId}) RETURN COUNT { (p)-[:HAS_PHOTO]->(:Photo) } AS photos
    ").param("personId", person_id)).await.map_err(internal)?;
    let photos: i64 = rows.next().await.map_err(internal)?.map(|r| r.get("photos").unwrap_or_default()).unwrap_or_default();
    if photos >= MAX_PHOTOS {
        return Err(bad(&format!("You can have up to {MAX_PHOTOS} photos. Remove one to add another.")));
    }
    Ok(())
}

fn photo_key(person_id: &str, photo_id: &str) -> String {
    format!("photos/{person_id}/{photo_id}")
}

#[derive(Deserialize)]
struct UploadRequest {
    content_type: String,
    size: i64,
}

#[derive(Serialize)]
struct Upload {
    upload_id: String, //add the photo with it once the file is in
    url: String, //PUT the file here, with its Content-Type
}

//a url to upload a photo to, which add_photo adds once it's in
async fn start_upload(State(state): State<AppState>, user: AuthUser, Json(req): Json<UploadRequest>) -> Result<Json<Upload>, (StatusCode, String)> {
    if !TYPES.contains(&req.content_type.as_str()) {
        return Err(bad("Photos can be JPEG, PNG, WebP or GIF."));
    }
    if req.size <= 0 || req.size > MAX_BYTES {
        return Err(too_big());
    }
    check_room(&state, &user.person_id).await?;
    let upload_id = uuid::Uuid::new_v4().to_string();
    let url = state.evidence_s3.put_object()
        .bucket(bucket(&state)?)
        .key(photo_key(&user.person_id, &upload_id))
        .content_type(&req.content_type)
        .presigned(PresigningConfig::expires_in(UPLOAD_URL_TTL).map_err(internal)?)
        .await
        .map_err(|e| internal(DisplayErrorContext(e)))?;
    Ok(Json(Upload { upload_id, url: url.uri().to_string() }))
}

async fn delete_file(state: &AppState, key: &str) {
    let Some(bucket) = state.evidence_bucket.as_deref() else { return };
    if let Err(e) = state.evidence_s3.delete_object().bucket(bucket).key(key).send().await {
        tracing::error!(key, "couldn't delete a photo: {}", DisplayErrorContext(e));
    }
}

#[derive(Deserialize)]
struct AddRequest {
    upload_id: String,
}

//adds a photo the logged in user uploaded, once it's in the bucket, and publishes PhotoAdded for review
async fn add_photo(State(state): State<AppState>, user: AuthUser, Json(req): Json<AddRequest>) -> Result<Json<Photo>, (StatusCode, String)> {
    let photo_id = uuid::Uuid::parse_str(&req.upload_id).map_err(|_| bad("That upload doesn't exist."))?.to_string();
    let key = photo_key(&user.person_id, &photo_id);
    let head = state.evidence_s3.head_object().bucket(bucket(&state)?).key(&key).send().await.map_err(|e| {
        if e.as_service_error().is_some_and(|e| e.is_not_found()) { bad("That upload didn't arrive. Try again.") } else { internal(DisplayErrorContext(e)) }
    })?;
    let size = head.content_length().unwrap_or_default();
    let content_type = head.content_type().unwrap_or_default().to_string();
    let rejected = if size > MAX_BYTES {
        Some(too_big())
    } else if !TYPES.contains(&content_type.as_str()) {
        Some(bad("Photos can be JPEG, PNG, WebP or GIF."))
    } else {
        check_room(&state, &user.person_id).await.err()
    };
    if let Some(rejected) = rejected {
        delete_file(&state, &key).await;
        return Err(rejected);
    }

    //MERGEd on the upload's id, so adding it twice adds it once
    let mut rows = state.graph.execute(query(&format!("
        MATCH (p:Person {{id: $personId}})
        MERGE (p)-[:HAS_PHOTO]->(ph:Photo {{id: $photoId}})
        ON CREATE SET ph:Profile, ph.key = $key, ph.contentType = $contentType, ph.size = $size, ph.status = 'unreviewed',
                      ph.createdAt = datetime()
        RETURN {PHOTO} AS photo
    "))
        .param("personId", user.person_id.as_str())
        .param("photoId", photo_id.as_str())
        .param("key", key.as_str())
        .param("contentType", content_type)
        .param("size", size)
    ).await.map_err(internal)?;
    let row: Row = rows.next().await.map_err(internal)?.ok_or_else(|| internal("no person"))?.get("photo").map_err(internal)?;
    drop(rows);

    //the photo is usable unreviewed, so a failed publish is only logged
    if let Err(e) = events::publish(&state.bus, "atlas.people", "PhotoAdded", 1, json!({"personId": user.person_id, "photoId": photo_id})).await {
        tracing::error!("couldn't publish PhotoAdded: {e}");
    }
    Ok(Json(view(&state, row).await?))
}

//removes one of the logged in user's photos, and its file
async fn remove_photo(State(state): State<AppState>, user: AuthUser, Path(photo_id): Path<String>) -> Result<StatusCode, (StatusCode, String)> {
    let mut rows = state.graph.execute(query("
        MATCH (:Person {id: $personId})-[:HAS_PHOTO]->(ph:Photo {id: $photoId})
        WITH ph, ph.key AS key
        DETACH DELETE ph
        RETURN key
    ").param("personId", user.person_id).param("photoId", photo_id)).await.map_err(internal)?;
    let key: String = rows.next().await.map_err(internal)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "That photo isn't there anymore.".to_string()))?
        .get("key").map_err(internal)?;
    drop(rows);
    delete_file(&state, &key).await;
    Ok(StatusCode::NO_CONTENT)
}
