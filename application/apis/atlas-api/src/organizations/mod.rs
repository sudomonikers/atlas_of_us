//Organization accounts on the data API (documentation/architecture/data_api.md): a person asks for one for an
//Organization, an admin approves or declines it, and its owner sets up metered billing through Stripe Checkout, makes
//and revokes keys, and sees how many calls it has made. The data API itself, which answers those keys, is
//apis/atlas-data-api
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get, post},
};
use neo4rs::query;
use rand::{RngExt, distr::Alphanumeric};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    auth::{AdminUser, AuthUser},
    state::AppState,
};

const KEY_PREFIX: &str = "atlas_co_";
const KEY_LENGTH: usize = 40;
const SHOWN_LENGTH: usize = 13; //the prefix and four characters, to tell keys apart
const MAX_KEYS: i64 = 25;
const MAX_NAME: usize = 100;

type Refusal = (StatusCode, String);

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(mine).post(ask))
        .route("/pending", get(pending))
        .route("/{id}/approve", post(approve))
        .route("/{id}/decline", post(decline))
        .route("/{id}/checkout", post(checkout))
        .route("/{id}/confirm", post(confirm))
        .route("/{id}/portal", post(portal))
        .route("/{id}/keys", get(keys).post(make_key))
        .route("/{id}/keys/{key}", delete(revoke_key))
        .route("/{id}/usage", get(usage))
}

fn internal(e: impl std::fmt::Display) -> Refusal {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn not_found() -> Refusal {
    (StatusCode::NOT_FOUND, "That organization doesn't exist, or isn't yours.".to_string())
}

//where Stripe sends an owner back to: the business site's organization page
fn back_to(organization_id: &str) -> String {
    let site = std::env::var("BUSINESS_URL").unwrap_or_else(|_| "http://localhost:5175".to_string());
    format!("{site}/organization/{organization_id}")
}

// ---------------------------------------------------------------------------------------------------------------------
// The organizations a person belongs to, and asking for an account
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct Organization {
    id: String,
    name: String,
    status: String, //pending, verified or declined
    role: String, //owner or member
    billing: bool, //whether billing is set up, so its keys are answered
    requested_at: Option<String>,
}

const ORGANIZATION_COLUMNS: &str = "o.id AS id, o.name AS name, o.status AS status, m.role AS role,
    o.stripeSubscriptionItemId IS NOT NULL AS billing, toString(o.requestedAt) AS requested_at";

//the organizations they belong to, newest first
async fn mine(State(state): State<AppState>, user: AuthUser) -> Result<Json<Vec<Organization>>, Refusal> {
    let mut rows = state.graph.execute(query(&format!("
        MATCH (:Person {{id: $personId}})-[m:MEMBER_OF]->(o:Organization)
        RETURN {ORGANIZATION_COLUMNS}
        ORDER BY o.requestedAt DESC
    ")).param("personId", user.person_id)).await.map_err(internal)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        found.push(row.to::<Organization>().map_err(internal)?);
    }
    Ok(Json(found))
}

#[derive(Deserialize)]
pub struct AskPayload {
    name: String,
}

//asks for an account for an organization. The name resolves to the Organization with the same key, which may exist
//already from where people have worked, or a new one. One that has an account, or one waiting, can't be asked for
//again; one that was declined can
async fn ask(State(state): State<AppState>, user: AuthUser, Json(body): Json<AskPayload>) -> Result<Json<Organization>, Refusal> {
    let name = body.name.trim();
    if name.chars().count() > MAX_NAME {
        return Err((StatusCode::BAD_REQUEST, format!("An organization's name can be up to {MAX_NAME} characters.")));
    }
    let key = atlas_shared::social::organization_key(name)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Give your organization's name.".to_string()))?;
    //the lock is taken before the status is read, so two people asking at once can't both own it
    let mut rows = state.graph.execute(query(&format!("
        MATCH (p:Person {{id: $personId}})
        MERGE (o:Organization {{key: $key}})
          ON CREATE SET o.id = randomUUID(), o.name = $name, o.createdAt = datetime()
        SET o.lock = true REMOVE o.lock
        WITH p, o, coalesce(o.status IN ['pending', 'verified'], false) AS taken
        CALL (p, o, taken) {{
            WITH * WHERE NOT taken
            SET o.status = 'pending', o.requestedAt = datetime()
            REMOVE o.verifiedAt
            MERGE (p)-[m:MEMBER_OF]->(o)
            SET m.role = 'owner', m.since = datetime()
        }}
        WITH p, o, taken
        OPTIONAL MATCH (p)-[m:MEMBER_OF]->(o)
        RETURN taken, {ORGANIZATION_COLUMNS}
    "))
        .param("personId", user.person_id)
        .param("key", key)
        .param("name", name)
    ).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| internal("asking for an organization found no person"))?;
    let taken: bool = row.get("taken").map_err(internal)?;
    let role: Option<String> = row.get("role").map_err(internal)?;
    if taken && role.is_none() {
        return Err((StatusCode::CONFLICT, "That organization already has an account, or one waiting for approval. Ask its owner to add you.".to_string()));
    }
    if taken {
        return Err((StatusCode::CONFLICT, "You've already asked for this organization's account.".to_string()));
    }
    Ok(Json(row.to::<Organization>().map_err(internal)?))
}

// ---------------------------------------------------------------------------------------------------------------------
// Approving, for admins
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct Waiting {
    id: String,
    name: String,
    requested_at: Option<String>,
    owner: Option<String>, //the name of whoever asked
    owner_email: Option<String>,
    worked_there: i64, //how many people in the Atlas have worked there
}

//the organizations waiting for approval, oldest first
async fn pending(State(state): State<AppState>, _admin: AdminUser) -> Result<Json<Vec<Waiting>>, Refusal> {
    let mut rows = state.graph.execute(query("
        MATCH (o:Organization {status: 'pending'})
        OPTIONAL MATCH (p:Person)-[:MEMBER_OF {role: 'owner'}]->(o)
        RETURN o.id AS id, o.name AS name, toString(o.requestedAt) AS requested_at,
               trim(coalesce(p.firstName, '') + ' ' + coalesce(p.lastName, '')) AS owner, p.email AS owner_email,
               COUNT { MATCH (w:Person)-[:WORKED_AT]->(o) RETURN DISTINCT w } AS worked_there
        ORDER BY o.requestedAt
    ")).await.map_err(internal)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        found.push(row.to::<Waiting>().map_err(internal)?);
    }
    Ok(Json(found))
}

async fn decide(state: &AppState, id: &str, approve: bool) -> Result<StatusCode, Refusal> {
    let mut rows = state.graph.execute(query("
        MATCH (o:Organization {id: $id, status: 'pending'})
        SET o.status = CASE WHEN $approve THEN 'verified' ELSE 'declined' END,
            o.verifiedAt = CASE WHEN $approve THEN datetime() END
        RETURN o.id AS id
    ").param("id", id).param("approve", approve)).await.map_err(internal)?;
    match rows.next().await.map_err(internal)? {
        Some(_) => Ok(StatusCode::NO_CONTENT),
        None => Err((StatusCode::NOT_FOUND, "That organization isn't waiting for approval.".to_string())),
    }
}

async fn approve(State(state): State<AppState>, _admin: AdminUser, Path(id): Path<String>) -> Result<StatusCode, Refusal> {
    decide(&state, &id, true).await
}

async fn decline(State(state): State<AppState>, _admin: AdminUser, Path(id): Path<String>) -> Result<StatusCode, Refusal> {
    decide(&state, &id, false).await
}

// ---------------------------------------------------------------------------------------------------------------------
// Billing, for owners
// ---------------------------------------------------------------------------------------------------------------------

//an organization the person owns, with its status and who it is at Stripe
struct Owned {
    status: String,
    customer: Option<String>,
}

async fn owned(state: &AppState, person_id: &str, id: &str) -> Result<Owned, Refusal> {
    let mut rows = state.graph.execute(query("
        MATCH (:Person {id: $personId})-[:MEMBER_OF {role: 'owner'}]->(o:Organization {id: $id})
        RETURN o.status AS status, o.stripeCustomerId AS customer
    ").param("personId", person_id).param("id", id)).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(not_found)?;
    Ok(Owned { status: row.get("status").map_err(internal)?, customer: row.get("customer").map_err(internal)? })
}

async fn verified(state: &AppState, person_id: &str, id: &str) -> Result<Owned, Refusal> {
    let organization = owned(state, person_id, id).await?;
    if organization.status != "verified" {
        return Err((StatusCode::BAD_REQUEST, "Your organization's account is waiting for approval.".to_string()));
    }
    Ok(organization)
}

fn stripe(state: &AppState) -> Result<&crate::credits::stripe::Stripe, Refusal> {
    state.stripe.as_ref().ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Billing isn't set up here.".to_string()))
}

#[derive(Serialize)]
pub struct Redirect {
    url: String,
}

//starts a Stripe checkout that subscribes the organization to the metered price
async fn checkout(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Redirect>, Refusal> {
    let organization = verified(&state, &user.person_id, &id).await?;
    let session = stripe(&state)?.create_organization_checkout(&id, organization.customer.as_deref(), &back_to(&id))
        .await.map_err(internal)?;
    Ok(Json(Redirect { url: session.url.ok_or_else(|| internal("stripe made a checkout with no url"))? }))
}

#[derive(Deserialize)]
pub struct ConfirmPayload {
    checkout: String, //the Checkout Session's id, which Stripe sends them back with
}

//keeps who the organization is at Stripe and the subscription item its calls are billed on, once Stripe says the
//checkout is complete. The checkout must be the organization's
async fn confirm(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>, Json(body): Json<ConfirmPayload>) -> Result<StatusCode, Refusal> {
    verified(&state, &user.person_id, &id).await?;
    let session = stripe(&state)?.checkout(&body.checkout).await.map_err(internal)?;
    if session.client_reference_id.as_deref() != Some(id.as_str()) {
        return Err((StatusCode::BAD_REQUEST, "That checkout isn't for this organization.".to_string()));
    }
    let (Some("complete"), Some(subscription), Some(customer)) = (session.status.as_deref(), &session.subscription, &session.customer) else {
        return Err((StatusCode::BAD_REQUEST, "That checkout isn't finished.".to_string()));
    };
    let item = subscription.item().ok_or_else(|| internal("the organization's subscription has no item"))?;
    state.graph.run(query("
        MATCH (o:Organization {id: $id})
        SET o.stripeCustomerId = $customer, o.stripeSubscriptionId = $subscription, o.stripeSubscriptionItemId = $item
    ")
        .param("id", id)
        .param("customer", customer.as_str())
        .param("subscription", subscription.id.as_str())
        .param("item", item)
    ).await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

//Stripe's page for the organization's invoices, card and subscription
async fn portal(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Redirect>, Refusal> {
    let organization = verified(&state, &user.person_id, &id).await?;
    let customer = organization.customer.ok_or_else(|| (StatusCode::BAD_REQUEST, "Set up billing first.".to_string()))?;
    Ok(Json(Redirect { url: stripe(&state)?.portal_to(&customer, &back_to(&id)).await.map_err(internal)? }))
}

// ---------------------------------------------------------------------------------------------------------------------
// Keys and usage, for owners
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct Key {
    id: String,
    name: String,
    prefix: String,
    created_at: String,
    last_used_at: Option<String>,
}

#[derive(Serialize)]
pub struct NewKey {
    key: String, //the key itself, the one time it's seen
    api_key: Key,
}

#[derive(Deserialize)]
pub struct KeyPayload {
    name: String,
}

const KEY_COLUMNS: &str = "k.id AS id, k.name AS name, k.prefix AS prefix, toString(k.createdAt) AS created_at,
                           toString(k.lastUsedAt) AS last_used_at";

async fn keys(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Vec<Key>>, Refusal> {
    owned(&state, &user.person_id, &id).await?;
    let mut rows = state.graph.execute(query(&format!("
        MATCH (:Organization {{id: $id}})-[:HAS_API_KEY]->(k:OrganizationKey)
        RETURN {KEY_COLUMNS} ORDER BY k.createdAt DESC
    ")).param("id", id)).await.map_err(internal)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        found.push(row.to::<Key>().map_err(internal)?);
    }
    Ok(Json(found))
}

//makes a key for a verified organization, and gives it back once. Billing can be set up before or after
async fn make_key(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>, Json(body): Json<KeyPayload>) -> Result<Json<NewKey>, Refusal> {
    verified(&state, &user.person_id, &id).await?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err((StatusCode::BAD_REQUEST, "Give the key a name of up to 60 characters.".to_string()));
    }
    let random: String = rand::rng().sample_iter(Alphanumeric).take(KEY_LENGTH).map(char::from).collect();
    let key = format!("{KEY_PREFIX}{random}");
    let hash: String = Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    //the count and the create are one query, so two at once can't pass the limit together
    let mut rows = state.graph.execute(query(&format!("
        MATCH (o:Organization {{id: $id}})
        OPTIONAL MATCH (o)-[:HAS_API_KEY]->(existing:OrganizationKey)
        WITH o, count(existing) AS keys WHERE keys < $max
        CREATE (o)-[:HAS_API_KEY]->(k:OrganizationKey {{id: randomUUID(), hash: $hash, name: $name, prefix: $prefix, createdAt: datetime()}})
        RETURN {KEY_COLUMNS}
    "))
        .param("id", id)
        .param("max", MAX_KEYS)
        .param("hash", hash)
        .param("name", name)
        .param("prefix", &key[..SHOWN_LENGTH])
    ).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| (
        StatusCode::CONFLICT,
        format!("Your organization has {MAX_KEYS} keys, the most there can be. Revoke one to make another."),
    ))?;
    Ok(Json(NewKey { key, api_key: row.to::<Key>().map_err(internal)? }))
}

//revokes a key: it goes, and the next call with it is refused. Its hours of usage stay with the organization
async fn revoke_key(State(state): State<AppState>, user: AuthUser, Path((id, key)): Path<(String, String)>) -> Result<StatusCode, Refusal> {
    owned(&state, &user.person_id, &id).await?;
    let mut rows = state.graph.execute(query("
        MATCH (:Organization {id: $id})-[:HAS_API_KEY]->(k:OrganizationKey {id: $key})
        DETACH DELETE k
        RETURN count(*) AS revoked
    ").param("id", id).param("key", key)).await.map_err(internal)?;
    let revoked: i64 = rows.next().await.map_err(internal)?.map(|row| row.get("revoked")).transpose().map_err(internal)?.unwrap_or(0);
    match revoked {
        0 => Err((StatusCode::NOT_FOUND, "That key doesn't exist.".to_string())),
        _ => Ok(StatusCode::NO_CONTENT),
    }
}

#[derive(Serialize, Deserialize)]
pub struct Day {
    day: String,
    calls: i64,
}

#[derive(Serialize)]
pub struct Usage {
    this_month: i64, //calls since the start of the calendar month, in UTC
    days: Vec<Day>, //calls each day of the last 30 that had any
}

//how many calls the organization has made, from the graph's own counts, which Stripe receives each hour
async fn usage(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Usage>, Refusal> {
    owned(&state, &user.person_id, &id).await?;
    let mut rows = state.graph.execute(query("
        MATCH (o:Organization {id: $id})
        RETURN COLLECT {
                   MATCH (o)-[:HAD_USAGE]->(u:Usage) WHERE u.hour >= datetime() - duration({days: 30})
                   WITH toString(date(u.hour)) AS day, sum(u.calls) AS calls
                   RETURN {day: day, calls: calls} ORDER BY day
               } AS days,
               coalesce(COLLECT {
                   MATCH (o)-[:HAD_USAGE]->(u:Usage) WHERE u.hour >= datetime.truncate('month', datetime())
                   RETURN sum(u.calls)
               }[0], 0) AS this_month
    ").param("id", id)).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(not_found)?;
    Ok(Json(Usage { this_month: row.get("this_month").map_err(internal)?, days: row.get("days").map_err(internal)? }))
}
