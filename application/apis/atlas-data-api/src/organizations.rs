//Organization accounts, for the data site at data.atlas-of-us.com (documentation/architecture/data_api.md): a person
//asks for one for an Organization, an admin approves or declines it, and its owner sets up metered billing through
//Stripe Checkout, makes and revokes keys, and sees how many calls it has made. People sign in through atlas-api's
///api/auth and call these at /api/organizations with their token (atlas_shared::auth).
//
//An account is an item in the atlas-organization-accounts table, keyed by the Organization's id, with its owner
//(indexed by `byOwner`), its status (indexed by `byStatus`), its Stripe billing and how many keys it has. Keys are in
//atlas-organization-keys, and calls in atlas-usage, a count for each organization and hour
use std::collections::HashMap;

use atlas_shared::{
    auth::{AdminUser, AuthUser},
    store::{self, Item, ORGANIZATION_ACCOUNTS, ORGANIZATION_KEYS, USAGE, condition_failed, n, now, s},
    stripe::Stripe,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get, post},
};
use chrono::{Datelike, Duration, TimeZone, Utc};
use neo4rs::query;
use rand::{RngExt, distr::Alphanumeric};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{AppState, keys::KEY_PREFIX};

const KEY_LENGTH: usize = 40;
const SHOWN_LENGTH: usize = 13; //the prefix and four characters, to tell keys apart
const MAX_KEYS: i64 = 25;
const MAX_NAME: usize = 100;
const MAX_KEY_NAME: usize = 60;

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

//where Stripe sends an owner back to: the organization's page on the data site
fn back_to(state: &AppState, organization_id: &str) -> String {
    format!("{}/organization/{organization_id}", state.site)
}

//the names of Organizations, by id, from the graph
async fn names(state: &AppState, ids: Vec<String>) -> Result<HashMap<String, String>, Refusal> {
    let mut rows = state.graph.execute(query("MATCH (o:Organization) WHERE o.id IN $ids RETURN o.id AS id, o.name AS name")
        .param("ids", ids)).await.map_err(internal)?;
    let mut found = HashMap::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        found.insert(row.get::<String>("id").map_err(internal)?, row.get::<String>("name").map_err(internal)?);
    }
    Ok(found)
}

// ---------------------------------------------------------------------------------------------------------------------
// The organizations a person owns, and asking for an account
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Organization {
    id: String,
    name: String,
    status: String, //pending, verified or declined
    role: String, //owner
    billing: bool, //whether billing is set up, so its keys are answered
    requested_at: Option<String>,
}

fn organization(account: &Item, name: String) -> Organization {
    Organization {
        id: account.str("organizationId").unwrap_or_default(),
        name,
        status: account.str("status").unwrap_or_default(),
        role: "owner".to_string(),
        billing: account.has("stripeSubscriptionItemId"),
        requested_at: account.str("requestedAt"),
    }
}

//the organizations they own, newest first
async fn mine(State(state): State<AppState>, user: AuthUser) -> Result<Json<Vec<Organization>>, Refusal> {
    let owned = store::query(&state.db, ORGANIZATION_ACCOUNTS, Some("byOwner"), "#ownerId = :id", &[(":id", s(user.person_id))], true)
        .await.map_err(internal)?;
    let names = names(&state, owned.iter().filter_map(|a| a.str("organizationId")).collect()).await?;
    Ok(Json(owned.iter().map(|a| organization(a, names.get(&a.str("organizationId").unwrap_or_default()).cloned().unwrap_or_default())).collect()))
}

#[derive(Deserialize)]
pub struct AskPayload {
    name: String,
}

//asks for an account for an organization. The name resolves to the Organization with the same key, which may exist
//already from where people have worked, or a new one (atlas_shared::social). One that has an account, or one waiting,
//can't be asked for again; one that was declined can
async fn ask(State(state): State<AppState>, user: AuthUser, Json(body): Json<AskPayload>) -> Result<Json<Organization>, Refusal> {
    let name = body.name.trim();
    if name.chars().count() > MAX_NAME {
        return Err((StatusCode::BAD_REQUEST, format!("An organization's name can be up to {MAX_NAME} characters.")));
    }
    let id = atlas_shared::social::resolve_organization(&state.graph, name).await.map_err(internal)?
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Give your organization's name.".to_string()))?;
    let requested_at = now();
    let asked = state.db.put_item().table_name(ORGANIZATION_ACCOUNTS)
        .item("organizationId", s(id.as_str()))
        .item("ownerId", s(user.person_id.as_str()))
        .item("status", s("pending"))
        .item("requestedAt", s(requested_at.as_str()))
        .condition_expression("attribute_not_exists(organizationId) OR #status = :declined")
        .expression_attribute_names("#status", "status")
        .expression_attribute_values(":declined", s("declined"))
        .send().await;
    match asked {
        Ok(_) => {}
        Err(e) if condition_failed(&e) => {
            let existing = store::get(&state.db, ORGANIZATION_ACCOUNTS, &[("organizationId", s(id.as_str()))]).await.map_err(internal)?;
            return Err(match existing.and_then(|a| a.str("ownerId")) {
                Some(owner) if owner == user.person_id => (StatusCode::CONFLICT, "You've already asked for this organization's account.".to_string()),
                _ => (StatusCode::CONFLICT, "That organization already has an account, or one waiting for approval. Ask its owner to add you.".to_string()),
            });
        }
        Err(e) => return Err(internal(store::error(e))),
    }
    let names = names(&state, vec![id.clone()]).await?;
    Ok(Json(Organization {
        name: names.get(&id).cloned().unwrap_or_else(|| name.to_string()),
        id,
        status: "pending".to_string(),
        role: "owner".to_string(),
        billing: false,
        requested_at: Some(requested_at),
    }))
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

//the organizations waiting for approval, oldest first, with who asked and how many people in the Atlas worked there
async fn pending(State(state): State<AppState>, _admin: AdminUser) -> Result<Json<Vec<Waiting>>, Refusal> {
    let waiting = store::query(&state.db, ORGANIZATION_ACCOUNTS, Some("byStatus"), "#status = :pending", &[(":pending", s("pending"))], false)
        .await.map_err(internal)?;
    let rows: Vec<HashMap<String, String>> = waiting.iter().map(|a| HashMap::from([
        ("id".to_string(), a.str("organizationId").unwrap_or_default()),
        ("owner".to_string(), a.str("ownerId").unwrap_or_default()),
        ("requestedAt".to_string(), a.str("requestedAt").unwrap_or_default()),
    ])).collect();
    let mut found = state.graph.execute(query("
        UNWIND $rows AS row
        MATCH (o:Organization {id: row.id})
        OPTIONAL MATCH (p:Person {id: row.owner})
        RETURN o.id AS id, o.name AS name, row.requestedAt AS requested_at,
               trim(coalesce(p.firstName, '') + ' ' + coalesce(p.lastName, '')) AS owner, p.email AS owner_email,
               COUNT { MATCH (w:Person)-[:WORKED_AT]->(o) RETURN DISTINCT w } AS worked_there
        ORDER BY row.requestedAt
    ").param("rows", rows)).await.map_err(internal)?;
    let mut list = Vec::new();
    while let Some(row) = found.next().await.map_err(internal)? {
        list.push(row.to::<Waiting>().map_err(internal)?);
    }
    Ok(Json(list))
}

async fn decide(state: &AppState, id: &str, approve: bool) -> Result<StatusCode, Refusal> {
    let mut decided = state.db.update_item().table_name(ORGANIZATION_ACCOUNTS).key("organizationId", s(id))
        .condition_expression("#status = :pending")
        .expression_attribute_names("#status", "status")
        .expression_attribute_values(":pending", s("pending"))
        .expression_attribute_values(":decided", s(if approve { "verified" } else { "declined" }));
    decided = match approve {
        true => decided.update_expression("SET #status = :decided, #verifiedAt = :now")
            .expression_attribute_names("#verifiedAt", "verifiedAt")
            .expression_attribute_values(":now", s(now())),
        false => decided.update_expression("SET #status = :decided"),
    };
    match decided.send().await {
        Ok(_) => Ok(StatusCode::NO_CONTENT),
        Err(e) if condition_failed(&e) => Err((StatusCode::NOT_FOUND, "That organization isn't waiting for approval.".to_string())),
        Err(e) => Err(internal(store::error(e))),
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

//an organization's account, when the person owns it
async fn owned(state: &AppState, person_id: &str, id: &str) -> Result<Item, Refusal> {
    store::get(&state.db, ORGANIZATION_ACCOUNTS, &[("organizationId", s(id))]).await.map_err(internal)?
        .filter(|account| account.str("ownerId").as_deref() == Some(person_id))
        .ok_or_else(not_found)
}

async fn verified(state: &AppState, person_id: &str, id: &str) -> Result<Item, Refusal> {
    let account = owned(state, person_id, id).await?;
    if account.str("status").as_deref() != Some("verified") {
        return Err((StatusCode::BAD_REQUEST, "Your organization's account is waiting for approval.".to_string()));
    }
    Ok(account)
}

fn stripe(state: &AppState) -> Result<&Stripe, Refusal> {
    state.stripe.as_ref().ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Billing isn't set up here.".to_string()))
}

#[derive(Serialize)]
pub struct Redirect {
    url: String,
}

//starts a Stripe checkout that subscribes the organization to the metered price
async fn checkout(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Redirect>, Refusal> {
    let account = verified(&state, &user.person_id, &id).await?;
    let customer = account.str("stripeCustomerId");
    let session = stripe(&state)?.create_organization_checkout(&id, customer.as_deref(), &back_to(&state, &id))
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
    let (expression, values) = store::set_expression(&[
        ("stripeCustomerId", s(customer.as_str())),
        ("stripeSubscriptionId", s(subscription.id.as_str())),
        ("stripeSubscriptionItemId", s(item)),
    ]);
    state.db.update_item().table_name(ORGANIZATION_ACCOUNTS).key("organizationId", s(id.as_str()))
        .update_expression(&expression)
        .set_expression_attribute_names(store::names(&expression))
        .set_expression_attribute_values(Some(values))
        .send().await.map_err(|e| internal(store::error(e)))?;
    Ok(StatusCode::NO_CONTENT)
}

//Stripe's page for the organization's invoices, card and subscription
async fn portal(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Redirect>, Refusal> {
    let account = verified(&state, &user.person_id, &id).await?;
    let customer = account.str("stripeCustomerId").ok_or_else(|| (StatusCode::BAD_REQUEST, "Set up billing first.".to_string()))?;
    Ok(Json(Redirect { url: stripe(&state)?.portal_to(&customer, &back_to(&state, &id)).await.map_err(internal)? }))
}

// ---------------------------------------------------------------------------------------------------------------------
// Keys and usage, for owners
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Key {
    id: String,
    name: String,
    prefix: String,
    created_at: String,
    last_used_at: Option<String>,
}

impl From<&Item> for Key {
    fn from(key: &Item) -> Self {
        Key {
            id: key.str("id").unwrap_or_default(),
            name: key.str("name").unwrap_or_default(),
            prefix: key.str("prefix").unwrap_or_default(),
            created_at: key.str("createdAt").unwrap_or_default(),
            last_used_at: key.str("lastUsedAt"),
        }
    }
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

//an organization's keys, newest first
async fn keys_of(state: &AppState, id: &str) -> Result<Vec<Item>, Refusal> {
    store::query(&state.db, ORGANIZATION_KEYS, Some("byOrganization"), "#organizationId = :id", &[(":id", s(id))], true)
        .await.map_err(internal)
}

async fn keys(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Vec<Key>>, Refusal> {
    owned(&state, &user.person_id, &id).await?;
    Ok(Json(keys_of(&state, &id).await?.iter().map(Key::from).collect()))
}

//adds `by` to how many keys the organization has, only up to MAX_KEYS. False when it's at it
async fn count_keys(state: &AppState, id: &str, by: i64) -> Result<bool, Refusal> {
    let counted = state.db.update_item().table_name(ORGANIZATION_ACCOUNTS).key("organizationId", s(id))
        .update_expression("ADD #keys :by")
        .condition_expression("attribute_exists(organizationId) AND (attribute_not_exists(#keys) OR #keys < :max OR :by < :zero)")
        .expression_attribute_names("#keys", "keys")
        .expression_attribute_values(":by", n(by))
        .expression_attribute_values(":max", n(MAX_KEYS))
        .expression_attribute_values(":zero", n(0))
        .send().await;
    match counted {
        Ok(_) => Ok(true),
        Err(e) if condition_failed(&e) => Ok(false),
        Err(e) => Err(internal(store::error(e))),
    }
}

//makes a key for a verified organization, and gives it back once. Billing can be set up before or after
async fn make_key(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>, Json(body): Json<KeyPayload>) -> Result<Json<NewKey>, Refusal> {
    verified(&state, &user.person_id, &id).await?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > MAX_KEY_NAME {
        return Err((StatusCode::BAD_REQUEST, format!("Give the key a name of up to {MAX_KEY_NAME} characters.")));
    }
    if !count_keys(&state, &id, 1).await? {
        return Err((StatusCode::CONFLICT, format!("Your organization has {MAX_KEYS} keys, the most there can be. Revoke one to make another.")));
    }
    let random: String = rand::rng().sample_iter(Alphanumeric).take(KEY_LENGTH).map(char::from).collect();
    let key = format!("{KEY_PREFIX}{random}");
    let hash: String = Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let api_key = Key {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_string(),
        prefix: key[..SHOWN_LENGTH].to_string(),
        created_at: now(),
        last_used_at: None,
    };
    let made = state.db.put_item().table_name(ORGANIZATION_KEYS)
        .item("hash", s(hash))
        .item("id", s(api_key.id.as_str()))
        .item("organizationId", s(id.as_str()))
        .item("name", s(api_key.name.as_str()))
        .item("prefix", s(api_key.prefix.as_str()))
        .item("createdAt", s(api_key.created_at.as_str()))
        .send().await;
    if let Err(e) = made {
        count_keys(&state, &id, -1).await?;
        return Err(internal(store::error(e)));
    }
    Ok(Json(NewKey { key, api_key }))
}

//revokes a key: it goes, and the next call with it is refused. Its calls stay with the organization
async fn revoke_key(State(state): State<AppState>, user: AuthUser, Path((id, key)): Path<(String, String)>) -> Result<StatusCode, Refusal> {
    owned(&state, &user.person_id, &id).await?;
    let gone = || (StatusCode::NOT_FOUND, "That key doesn't exist.".to_string());
    let hash = keys_of(&state, &id).await?.iter().find(|k| k.str("id").as_deref() == Some(key.as_str())).and_then(|k| k.str("hash"))
        .ok_or_else(gone)?;
    let removed = state.db.delete_item().table_name(ORGANIZATION_KEYS).key("hash", s(hash))
        .condition_expression("attribute_exists(#hash)")
        .expression_attribute_names("#hash", "hash")
        .send().await;
    match removed {
        Ok(_) => count_keys(&state, &id, -1).await.map(|_| StatusCode::NO_CONTENT),
        Err(e) if condition_failed(&e) => Err(gone()),
        Err(e) => Err(internal(store::error(e))),
    }
}

#[derive(Serialize)]
pub struct Day {
    day: String,
    calls: i64,
}

#[derive(Serialize)]
pub struct Usage {
    this_month: i64, //calls since the start of the calendar month, in UTC
    days: Vec<Day>, //calls each day of the last 30 that had any
}

//how many calls the organization has made, from its hours in atlas-usage, which Stripe receives each hour
async fn usage(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Usage>, Refusal> {
    owned(&state, &user.person_id, &id).await?;
    let today = Utc::now();
    let month_start = Utc.with_ymd_and_hms(today.year(), today.month(), 1, 0, 0, 0).single().unwrap_or(today);
    let from = (today - Duration::days(30)).min(month_start);
    let hours = store::query(&state.db, USAGE, None, "#organizationId = :id AND #hour >= :from",
        &[(":id", s(id.as_str())), (":from", s(from.format("%Y-%m-%dT%H:00:00Z").to_string()))], false).await.map_err(internal)?;
    let since_30_days = (today - Duration::days(30)).format("%Y-%m-%dT%H:00:00Z").to_string();
    let since_month = month_start.format("%Y-%m-%dT%H:00:00Z").to_string();
    let mut days: Vec<Day> = Vec::new();
    let mut this_month = 0;
    for hour in &hours {
        let (key, calls) = (hour.str("hour").unwrap_or_default(), hour.int("calls"));
        if key >= since_month {
            this_month += calls;
        }
        if key >= since_30_days {
            let day = key.get(..10).unwrap_or_default().to_string();
            match days.last_mut() {
                Some(last) if last.day == day => last.calls += calls,
                _ => days.push(Day { day, calls }),
            }
        }
    }
    Ok(Json(Usage { this_month, days }))
}
