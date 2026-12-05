//Organization keys: finding the organization a call's key belongs to, and counting the call for billing.
//A key is `atlas_co_` and 40 letters and digits, sent as a bearer token. CloudFront's edge function moves it into
//x-atlas-token, since CloudFront signs its requests here in Authorization; running locally, Authorization is read too.
//The atlas-organization-keys table keeps a SHA-256 hash of it. Only a verified organization with billing set up is
//answered. Each call to /v1, and each MCP tool call, adds one to the organization's hour in atlas-usage, which the
//hourly usage report in atlas-jobs sends to Stripe
use axum::{
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use atlas_shared::store::{self, ORGANIZATION_ACCOUNTS, ORGANIZATION_KEYS, USAGE, condition_failed, n, now, s};
use chrono::{DurationRound, TimeDelta, Utc};
use sha2::{Digest, Sha256};

use crate::{AppState, failure::{Failure, internal}};

pub const KEY_PREFIX: &str = "atlas_co_";
const TOKEN_HEADER: &str = "x-atlas-token";

//the organization and key a call came with
#[derive(Clone, Debug)]
pub struct Caller {
    pub organization_id: String,
    pub key_id: String,
}

fn hash(key: &str) -> String {
    Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

//the start of the hour a call falls in, such as 2026-12-03T14:00:00Z
fn this_hour() -> String {
    Utc::now().duration_trunc(TimeDelta::hours(1)).unwrap_or_else(|_| Utc::now()).format("%Y-%m-%dT%H:00:00Z").to_string()
}

//a key's organization, and whether it may call. When `count` and it may, the call is counted
async fn find(state: &AppState, key: &str, count: bool) -> Result<Caller, Failure> {
    let refused = || Failure::new(StatusCode::UNAUTHORIZED, "That key isn't valid. Make one on data.atlas-of-us.com.");
    let used = state.db.update_item().table_name(ORGANIZATION_KEYS).key("hash", s(hash(key)))
        .update_expression("SET #lastUsedAt = :now")
        .condition_expression("attribute_exists(#hash)")
        .expression_attribute_names("#lastUsedAt", "lastUsedAt")
        .expression_attribute_names("#hash", "hash")
        .expression_attribute_values(":now", s(now()))
        .return_values(aws_sdk_dynamodb::types::ReturnValue::AllNew)
        .send().await;
    let key = match used {
        Ok(used) => store::Item(used.attributes.unwrap_or_default()),
        Err(e) if condition_failed(&e) => return Err(refused()),
        Err(e) => return Err(internal(store::error(e))),
    };
    let caller = Caller { organization_id: key.str("organizationId").ok_or_else(refused)?, key_id: key.str("id").ok_or_else(refused)? };
    let account = store::get(&state.db, ORGANIZATION_ACCOUNTS, &[("organizationId", s(caller.organization_id.as_str()))]).await
        .map_err(internal)?.unwrap_or_default();
    let status = account.str("status");
    if status.as_deref() != Some("verified") || !account.has("stripeSubscriptionItemId") {
        return Err(Failure::new(StatusCode::PAYMENT_REQUIRED, match status.as_deref() {
            Some("verified") => "Set up billing for your organization on data.atlas-of-us.com to use the data API.",
            Some("declined") => "Your organization's account was declined.",
            _ => "Your organization's account is waiting for approval.",
        }));
    }
    if count {
        add_call(state, &caller.organization_id).await.map_err(internal)?;
    }
    Ok(caller)
}

//adds one to the organization's calls this hour, and keeps the hour in the unreported index until the usage report
//sends it
async fn add_call(state: &AppState, organization_id: &str) -> Result<(), atlas_shared::BoxError> {
    state.db.update_item().table_name(USAGE)
        .key("organizationId", s(organization_id))
        .key("hour", s(this_hour()))
        .update_expression("ADD #calls :one SET #unreported = :yes")
        .expression_attribute_names("#calls", "calls")
        .expression_attribute_names("#unreported", "unreported")
        .expression_attribute_values(":one", n(1))
        .expression_attribute_values(":yes", s("yes"))
        .send().await.map_err(store::error)?;
    Ok(())
}

//counts an MCP tool call. A count that can't be made is logged, and the call still answered
pub async fn count(state: &AppState, caller: &Caller, tool: &str) {
    match add_call(state, &caller.organization_id).await {
        Ok(()) => tracing::info!(tool, organization_id = caller.organization_id, key_id = caller.key_id, "data api call"),
        Err(e) => tracing::error!(tool, organization_id = caller.organization_id, "couldn't count a call: {e}"),
    }
}

fn credential(request: &Request) -> Option<String> {
    let headers = request.headers();
    headers.get(TOKEN_HEADER).and_then(|v| v.to_str().ok()).map(str::to_string)
        .or_else(|| headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer ")).map(str::to_string))
        .map(|c| c.trim().to_string())
        .filter(|c| c.starts_with(KEY_PREFIX))
}

//finds who's calling before any route runs, and turns away anyone without a working key. /v1 calls are counted here;
//MCP tool calls count themselves, so starting a session and listing the tools are free
pub async fn authenticate(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    let Some(key) = credential(&request) else {
        return refuse(Failure::new(StatusCode::UNAUTHORIZED, "Send your organization's key as a bearer token: Authorization: Bearer atlas_co_..."));
    };
    let count = request.uri().path().starts_with("/v1");
    match find(&state, &key, count).await {
        Ok(caller) => {
            if count {
                tracing::info!(route = request.uri().path(), organization_id = caller.organization_id, key_id = caller.key_id, "data api call");
            }
            request.extensions_mut().insert(caller);
            next.run(request).await
        }
        Err(failure) => refuse(failure),
    }
}

//a refusal, with the header that tells MCP clients to send a credential when it's a 401
fn refuse(failure: Failure) -> Response {
    let unauthorized = failure.0 == StatusCode::UNAUTHORIZED;
    let mut response = failure.into_response();
    if unauthorized {
        response.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    }
    response
}
