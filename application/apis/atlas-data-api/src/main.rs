//The Atlas data API at data.atlas-of-us.com: reference data and population statistics for organizations, over a
//versioned REST API under /v1 and over MCP at /mcp, with an organization key on every call, and the organization
//accounts the data site manages at /api/organizations, for people signed in.
//See documentation/architecture/data_api.md and documentation/architecture/ADRs/hub_and_spokes.md
mod failure;
mod keys;
mod lucene;
mod mcp;
mod organizations;
mod reference;
mod stats;

use std::{env, io::IsTerminal, time::Duration};

use axum::{
    Router,
    extract::{MatchedPath, Request},
    middleware,
    response::Response,
    routing::get,
};
use atlas_shared::{auth::{Auth, SignedIn}, stripe::Stripe};
use neo4rs::Graph;
use tower_http::{
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, RequestId, SetRequestIdLayer},
    trace::TraceLayer,
};
use tracing::Span;

#[derive(Clone)]
pub struct AppState {
    pub graph: Graph,
    pub bedrock: aws_sdk_bedrockruntime::Client,
    pub db: aws_sdk_dynamodb::Client, //organization accounts, keys and usage (atlas_shared::store)
    pub auth: Auth, //checks the tokens people sign in to the data site with
    pub stripe: Option<Stripe>, //organizations' billing. None when STRIPE_SECRET_KEY isn't set
    pub site: String, //the data site, which Stripe sends owners back to
}

impl SignedIn for AppState {
    fn auth(&self) -> &Auth {
        &self.auth
    }
}

#[tokio::main]
async fn main() {
    //readable text in a terminal, and json lines everywhere else so their fields can be searched
    let logs = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()));
    if std::io::stdout().is_terminal() {
        logs.init();
    } else {
        logs.json().flatten_event(true).init();
    }

    let graph = Graph::new(
        env::var("NEO4J_URI").unwrap_or_else(|_| "127.0.0.1:7687".to_string()),
        env::var("NEO4J_USER").unwrap_or_else(|_| "neo4j".to_string()),
        env::var("NEO4J_PASSWORD").unwrap_or_else(|_| "neo".to_string()),
    ).unwrap();
    let aws = aws_config::load_defaults(aws_config::BehaviorVersion::latest()).await;
    let db = atlas_shared::store::client(&aws);
    let http = reqwest::Client::builder().timeout(Duration::from_secs(10)).build().unwrap();
    let site = env::var("DATA_URL").unwrap_or_else(|_| "http://localhost:5176".to_string());
    let state = AppState {
        graph,
        bedrock: aws_sdk_bedrockruntime::Client::new(&aws),
        auth: Auth::from_env(http.clone(), db.clone()),
        stripe: env::var("STRIPE_SECRET_KEY").ok().map(|key| Stripe::new(http, key, site.clone())),
        db,
        site,
    };

    let v1 = Router::new()
        .route("/occupations", get(reference::search_occupations))
        .route("/occupations/{id}", get(reference::get_occupation))
        .route("/skills", get(reference::search_skills))
        .route("/skills/{id}", get(reference::get_skill))
        .route("/topics", get(reference::search_topics))
        .route("/topics/{id}", get(reference::get_topic))
        .route("/abilities", get(reference::list_abilities))
        .route("/abilities/{id}", get(reference::get_ability))
        .route("/organizations", get(reference::search_organizations))
        .route("/stats/population", get(stats::population))
        .route("/stats/skills/{id}/levels", get(stats::skill_levels))
        .route("/stats/skills/{id}/held-with", get(stats::skills_held_with))
        .route("/stats/topics/{id}/levels", get(stats::topic_levels))
        .route("/stats/traits/{name}", get(stats::trait_spread))
        .route("/stats/abilities/{id}", get(stats::ability_spread))
        .route("/stats/organizations/{id}/skills", get(stats::organization_skills));

    //an organization key on every call to /v1 and /mcp
    let keyed = Router::new()
        .nest("/v1", v1)
        .nest("/mcp", mcp::router(state.clone()))
        .layer(middleware::from_fn_with_state(state.clone(), keys::authenticate));

    let app = Router::new()
        .merge(keyed)
        .nest("/api/organizations", organizations::router())
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(TraceLayer::new_for_http()
            .make_span_with(request_span)
            .on_request(|_: &Request, _: &Span| tracing::info!("started"))
            .on_response(|res: &Response, latency: Duration, _: &Span| {
                tracing::info!(status = res.status().as_u16(), latency_ms = latency.as_millis() as u64, "finished");
            }))
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
        .with_state(state);

    //lambda sets AWS_LAMBDA_RUNTIME_API, otherwise run as a normal server
    if env::var("AWS_LAMBDA_RUNTIME_API").is_ok() {
        lambda_http::run(app).await.unwrap();
        return;
    }
    let address = format!("0.0.0.0:{}", env::var("PORT").unwrap_or_else(|_| "3020".to_string()));
    let listener = tokio::net::TcpListener::bind(&address).await.unwrap();
    tracing::info!("data api started at {address}");
    axum::serve(listener, app).await.unwrap();
}

//the request's id and its route rather than its path, so requests group by endpoint
fn request_span(req: &Request) -> Span {
    let id = req.extensions().get::<RequestId>().and_then(|id| id.header_value().to_str().ok()).unwrap_or_default();
    let route = req.extensions().get::<MatchedPath>().map_or(req.uri().path(), |p| p.as_str());
    tracing::info_span!("request", id, method = %req.method(), route)
}
