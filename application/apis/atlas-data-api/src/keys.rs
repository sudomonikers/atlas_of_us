//Organization keys: finding the organization a call's key belongs to, and counting the call for billing.
//A key is `atlas_co_` and 40 letters and digits, sent as a bearer token. CloudFront's edge function moves it into
//x-atlas-token, since CloudFront signs its requests here in Authorization; running locally, Authorization is read too.
//An OrganizationKey keeps a SHA-256 hash of it. Only a verified organization with billing set up is answered.
//Each call to /v1, and each MCP tool call, adds one to its key's Usage for the hour, which the hourly usage report
//in atlas-jobs sends to Stripe
use axum::{
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use chrono::{DurationRound, TimeDelta, Utc};
use neo4rs::query;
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

//the start of the hour a call falls in, such as 2026-12-03T14:00:00Z. A key's Usage for it has the id `<key id>@<hour>`
fn this_hour() -> String {
    Utc::now().duration_trunc(TimeDelta::hours(1)).unwrap_or_else(|_| Utc::now()).format("%Y-%m-%dT%H:00:00Z").to_string()
}

//adds one to the key `k` of the organization `o` for the hour $hour. Usage.id is unique, so two calls at once share one
const COUNT_CALL: &str = "
    SET k.lastUsedAt = datetime()
    MERGE (u:Usage {id: k.id + '@' + $hour})
      ON CREATE SET u.hour = datetime($hour), u.calls = 0
    MERGE (k)-[:USED]->(u)
    MERGE (o)-[:HAD_USAGE]->(u)
    SET u.calls = u.calls + 1";

//a key's organization, and whether it may call. When `count` and it may, the call is counted in the same query
async fn find(state: &AppState, key: &str, count: bool) -> Result<Caller, Failure> {
    let mut rows = state.graph.execute(query(&format!("
        MATCH (o:Organization)-[:HAS_API_KEY]->(k:OrganizationKey {{hash: $hash}})
        WITH o, k, o.status = 'verified' AND o.stripeSubscriptionItemId IS NOT NULL AS open
        CALL (o, k, open) {{
            WITH * WHERE open AND $count
            {COUNT_CALL}
        }}
        RETURN o.id AS organization_id, k.id AS key_id, o.status AS status, open
    "))
        .param("hash", hash(key))
        .param("count", count)
        .param("hour", this_hour())
    ).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?
        .ok_or_else(|| Failure::new(StatusCode::UNAUTHORIZED, "That key isn't valid. Make one on business.atlas-of-us.com."))?;
    let status: Option<String> = row.get("status").map_err(internal)?;
    let open: bool = row.get("open").map_err(internal)?;
    if !open {
        return Err(Failure::new(StatusCode::PAYMENT_REQUIRED, match status.as_deref() {
            Some("verified") => "Set up billing for your organization on business.atlas-of-us.com to use the data API.",
            Some("declined") => "Your organization's account was declined.",
            _ => "Your organization's account is waiting for approval.",
        }));
    }
    Ok(Caller { organization_id: row.get("organization_id").map_err(internal)?, key_id: row.get("key_id").map_err(internal)? })
}

//counts an MCP tool call. A count that can't be made is logged, and the call still answered
pub async fn count(state: &AppState, caller: &Caller, tool: &str) {
    let counted = state.graph.run(query(&format!("
        MATCH (o:Organization {{id: $organizationId}})-[:HAS_API_KEY]->(k:OrganizationKey {{id: $keyId}})
        {COUNT_CALL}
    "))
        .param("organizationId", caller.organization_id.as_str())
        .param("keyId", caller.key_id.as_str())
        .param("hour", this_hour())
    ).await;
    match counted {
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
