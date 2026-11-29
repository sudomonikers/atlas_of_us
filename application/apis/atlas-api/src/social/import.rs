//importing contacts: the person uploads an export (LinkedIn's zip or Connections.csv, a vCard file, or Google Contacts'
//csv), atlas-jobs' social_import job reads it for the people in it and how they likely know each (for a credit, given
//back if it fails), and the person changes and confirms what it found. Confirming adds each they kept to their people,
//draws the link they chose, and records where each works. What it found is kept on the Person until they confirm or
//discard it. See documentation/architecture/social.md
use std::collections::HashSet;

use atlas_shared::social::{self, Candidate, Imported, Position};
use axum::{Json, Router, extract::State, http::StatusCode, routing::{get, post}};
use neo4rs::{Graph, query};
use serde::{Deserialize, Serialize};

use super::{Card, Failure, Link, Work, add_people, bad_request, draw, internal, record_work};
use crate::{auth::AuthUser, credits::{refund, spend}, evidence, helpers::jobs::queue, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(get_import).delete(discard))
        .route("/uploads", post(start_upload))
        .route("/read", post(read))
        .route("/confirm", post(confirm))
}

//the import's properties on the Person, which credits are spent and given back by
const FEATURE: &str = "socialImport";
//how long an export asked to be read is taken to be on its way. A job that hasn't read it by then has failed
const READING_MINUTES: i64 = 15;
const FILE_TYPES: [&str; 4] = ["application/zip", "text/csv", "text/vcard", "text/x-vcard"];
const MAX_FILE_NAME_CHARS: usize = 200;

//the import as it's kept on the person
#[derive(Deserialize)]
struct Kept {
    key: Option<String>,
    file_name: Option<String>,
    found: Option<String>, //json, once it's read
    reading: bool,
    asked: bool, //whether it was asked for since it was last read
    charged: bool, //whether a credit was spent on the last ask, and not given back yet
}

//the import as it's kept on the person. A credit spent on one that couldn't be read goes back here, which covers a job
//that never ran as well as one that failed
async fn kept(graph: &Graph, person_id: &str) -> Result<Kept, Failure> {
    let mut rows = graph.execute(query("
        MATCH (p:Person {id: $personId})
        WITH p, p.socialImportAskedAt AS asked,
             coalesce(p.socialImportAt, datetime({year: 1})) AS read,
             coalesce(p.socialImportFailedAt, datetime({year: 1})) AS failed
        RETURN p.socialImportKey AS key, p.socialImportFileName AS file_name, p.socialImport AS found,
               coalesce(asked > read AND asked > failed AND asked > datetime() - duration({minutes: $minutes}), false) AS reading,
               coalesce(asked > read, false) AS asked,
               coalesce(p.socialImportCharged, false) AS charged
    ").param("personId", person_id).param("minutes", READING_MINUTES)).await.map_err(internal)?;
    let mut kept = rows.next().await.map_err(internal)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "That person doesn't exist.".to_string()))?
        .to::<Kept>().map_err(internal)?;
    if kept.charged && kept.asked && !kept.reading {
        refund(graph, person_id, FEATURE).await.map_err(internal)?;
        kept.charged = false;
    }
    Ok(kept)
}

//someone in the export, by where they are in it
#[derive(Serialize)]
struct Shown {
    index: usize,
    #[serde(flatten)]
    candidate: Candidate,
}

#[derive(Serialize)]
pub struct Import {
    status: &'static str, //none, reading, ready or failed
    file_name: Option<String>,
    source: Option<String>, //linkedin, vcard or google
    contacts: Vec<Shown>,
    positions: Vec<Position>, //their own jobs, from a LinkedIn export
}

async fn import(graph: &Graph, person_id: &str) -> Result<Import, Failure> {
    let kept = kept(graph, person_id).await?;
    let status = if kept.reading { "reading" } else if kept.asked { "failed" } else if kept.found.is_some() { "ready" } else { "none" };
    let found: Option<Imported> = match (status, kept.found) {
        ("ready", Some(found)) => Some(serde_json::from_str(&found).map_err(internal)?),
        _ => None,
    };
    Ok(match found {
        Some(f) => Import {
            status,
            file_name: kept.file_name,
            source: Some(f.source),
            contacts: f.contacts.into_iter().enumerate().map(|(index, candidate)| Shown { index, candidate }).collect(),
            positions: f.positions,
        },
        None => Import { status, file_name: kept.file_name, source: None, contacts: Vec::new(), positions: Vec::new() },
    })
}

async fn get_import(State(state): State<AppState>, user: AuthUser) -> Result<Json<Import>, Failure> {
    Ok(Json(import(&state.graph, &user.person_id).await?))
}

#[derive(Deserialize)]
struct UploadRequest {
    size: i64,
    content_type: String,
}

//a url to upload the export to. Reading it is asked for with POST /read once it's in
async fn start_upload(State(state): State<AppState>, user: AuthUser, Json(req): Json<UploadRequest>) -> Result<Json<evidence::Upload>, Failure> {
    if !FILE_TYPES.contains(&req.content_type.as_str()) {
        return Err(bad_request("Upload a LinkedIn export (.zip or .csv), a vCard file (.vcf) or a Google Contacts .csv."));
    }
    Ok(Json(evidence::presign_upload(&state, &user.person_id, &req.content_type, req.size).await?))
}

#[derive(Deserialize)]
struct ReadRequest {
    upload_id: String,
    file_name: String,
}

//what atlas-jobs' social_import job is sent
#[derive(Serialize)]
struct ImportJob<'a> {
    person_id: &'a str,
    key: &'a str,
}

//asks for the export the person uploaded to be read, for a credit, in place of any import they hadn't confirmed
async fn read(State(state): State<AppState>, user: AuthUser, Json(req): Json<ReadRequest>) -> Result<Json<Import>, Failure> {
    let file_name = req.file_name.trim();
    if file_name.is_empty() || file_name.chars().count() > MAX_FILE_NAME_CHARS {
        return Err(bad_request(&format!("Give the file a name of {MAX_FILE_NAME_CHARS} characters or fewer.")));
    }
    let file = evidence::uploaded(&state, &user.person_id, &req.upload_id).await?;
    if !FILE_TYPES.contains(&file.content_type.as_str()) {
        evidence::delete_files(&state, &[file.key]).await;
        return Err(bad_request("Upload a LinkedIn export (.zip or .csv), a vCard file (.vcf) or a Google Contacts .csv."));
    }
    let current = kept(&state.graph, &user.person_id).await?;
    if current.reading {
        evidence::delete_files(&state, &[file.key]).await;
        return Err((StatusCode::CONFLICT, "I'm still reading your last export. Give me a moment.".to_string()));
    }

    spend(&state, &user.person_id, FEATURE).await?;
    state.graph.run(query("
        MATCH (p:Person {id: $personId})
        SET p.socialImportKey = $key, p.socialImportFileName = $fileName
        REMOVE p.socialImport, p.socialImportAt
    ").param("personId", user.person_id.as_str()).param("key", file.key.as_str()).param("fileName", file_name))
        .await.map_err(internal)?;
    if let Some(old) = current.key.filter(|old| *old != file.key) {
        evidence::delete_files(&state, &[old]).await;
    }
    if let Err(e) = queue(&state, "social_import", ImportJob { person_id: &user.person_id, key: &file.key }).await {
        tracing::error!("couldn't queue the contacts import: {e}");
        state.graph.run(query("MATCH (p:Person {id: $personId}) SET p.socialImportFailedAt = datetime()").param("personId", user.person_id.as_str()))
            .await.map_err(internal)?;
        refund(&state.graph, &user.person_id, FEATURE).await.map_err(internal)?;
    }
    Ok(Json(import(&state.graph, &user.person_id).await?))
}

//someone in the export they're adding, and how they know them, if they said
#[derive(Deserialize)]
struct Chosen {
    index: usize,
    #[serde(rename = "type")]
    kind_of: Option<String>,
    kind: Option<String>,
    closeness: Option<i64>,
}

#[derive(Deserialize)]
struct ConfirmRequest {
    chosen: Vec<Chosen>,
    #[serde(default)]
    positions: bool, //whether to add their own jobs from the export
}

#[derive(Serialize)]
struct Confirmed {
    people: usize,
    relationships: usize,
    jobs: usize,
}

//adds who they chose to their people, draws the links they chose from them to each, and records where each works. The
//import is done with after
async fn confirm(State(state): State<AppState>, user: AuthUser, Json(req): Json<ConfirmRequest>) -> Result<Json<Confirmed>, Failure> {
    let me = user.person_id.as_str();
    let kept = kept(&state.graph, me).await?;
    let (Some(found), Some(key)) = (kept.found.filter(|_| !kept.reading && !kept.asked), kept.key) else {
        return Err(bad_request("There's no export read to confirm. Upload it again."));
    };
    let imported: Imported = serde_json::from_str(&found).map_err(internal)?;

    let mut seen = HashSet::new();
    let mut chosen = Vec::new();
    for c in req.chosen.into_iter().filter(|c| seen.insert(c.index)) {
        let candidate = imported.contacts.get(c.index).ok_or_else(|| bad_request("That isn't one of the people in your export."))?;
        let link = match (c.kind_of, c.kind) {
            (Some(kind_of), Some(kind)) => {
                social::relationship(&kind_of, &kind).ok_or_else(|| bad_request("Pick how you know them."))?;
                if c.closeness.is_some_and(|c| !(1..=5).contains(&c)) {
                    return Err(bad_request("Closeness goes from 1 to 5."));
                }
                Some((kind_of, kind, c.closeness))
            }
            _ => None,
        };
        chosen.push((candidate, link));
    }

    //a card that can't be added as it is, such as one with an unreadable email, is added with what can be
    let cards: Vec<(Card, Option<String>)> = chosen.iter().map(|(c, _)| {
        let card = Card {
            name: c.name.chars().take(super::MAX_NAME_CHARS).collect(),
            emails: c.emails.iter().filter(|e| social::email_key(e).is_some()).take(super::MAX_HANDLES).cloned().collect(),
            phones: c.phones.iter().take(super::MAX_HANDLES).cloned().collect(),
            linkedin: c.linkedin.clone().filter(|l| social::linkedin_key(l).is_some()),
            note: None,
        };
        (card, c.existing.clone())
    }).collect();
    let ids = add_people(&state.graph, me, &cards, &imported.source).await.map_err(internal)?;

    let mut links = Vec::new();
    let mut work = Vec::new();
    for ((candidate, link), id) in chosen.iter().zip(&ids) {
        let Some(id) = id else { continue };
        if let Some((kind_of, kind, closeness)) = link {
            let rel = social::relationship(kind_of, kind).unwrap_or_default();
            links.push((Link {
                from: me.to_string(), to: id.clone(), kind_of: kind_of.clone(), kind: kind.clone(), closeness: *closeness,
                since: candidate.connected_on.clone(), note: None,
            }, rel));
        }
        if let Some(organization) = &candidate.organization {
            work.push(Work { person: id.clone(), organization: organization.clone(), title: candidate.title.clone(), from: None, to: None });
        }
    }
    let people = ids.iter().flatten().count();
    let relationships = links.len();
    if req.positions {
        work.extend(imported.positions.iter().map(|p| Work {
            person: me.to_string(), organization: p.organization.clone(), title: p.title.clone(), from: p.from.clone(), to: p.to.clone(),
        }));
    }
    draw(&state.graph, me, &links, &imported.source).await.map_err(internal)?;
    record_work(&state.graph, me, &work, &imported.source).await.map_err(internal)?;
    tracing::info!(people, relationships, jobs = work.len(), "confirmed a contacts import");

    done(&state, me, &key).await?;
    Ok(Json(Confirmed { people, relationships, jobs: work.len() }))
}

//forgets the import and deletes the export. The read it was is over, so the credit spent on it stays spent
async fn done(state: &AppState, person_id: &str, key: &str) -> Result<(), Failure> {
    state.graph.run(query("
        MATCH (p:Person {id: $personId})
        SET p.socialImportCharged = false
        REMOVE p.socialImport, p.socialImportAt, p.socialImportKey, p.socialImportFileName, p.socialImportAskedAt, p.socialImportFailedAt
    ").param("personId", person_id)).await.map_err(internal)?;
    evidence::delete_files(state, &[key.to_string()]).await;
    Ok(())
}

//throws away what the export showed, without adding any of it
async fn discard(State(state): State<AppState>, user: AuthUser) -> Result<StatusCode, Failure> {
    let kept = kept(&state.graph, &user.person_id).await?;
    if kept.reading {
        return Err((StatusCode::CONFLICT, "I'm still reading your export. Give me a moment.".to_string()));
    }
    if let Some(key) = kept.key {
        done(&state, &user.person_id, &key).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
