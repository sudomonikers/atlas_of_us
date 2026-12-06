//The soulmates API at soulmates.atlas-of-us.com: the soulmates spoke's own logic, for matching each person with the one person who fits them, at /api/soulmates, for people
//signed in through atlas-api's /api/auth. It reads the graph directly, writes the records it owns, writes the model only
//through atlas-shared's resolvers, and checks who's signed in with atlas_shared::auth.
//See documentation/architecture/ADRs/hub_and_spokes.md
use std::{env, io::IsTerminal, time::Duration};

use atlas_shared::auth::{Auth, SignedIn};
use axum::{
    Json, Router,
    extract::{MatchedPath, Request, State},
    http::StatusCode,
    response::Response,
    routing::get,
};
use neo4rs::{Graph, query};
use tower_http::{
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, RequestId, SetRequestIdLayer},
    trace::TraceLayer,
};
use tracing::Span;

#[derive(Clone)]
pub struct AppState {
    pub graph: Graph,
    pub auth: Auth, //checks the tokens people sign in to the soulmates site with
    pub site: String, //the soulmates site, which links and emails send people back to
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
    let state = AppState {
        graph,
        auth: Auth::from_env(http, db),
        site: env::var("SOULMATES_URL").unwrap_or_else(|_| "http://localhost:5177".to_string()),
    };

    let app = Router::new()
        .route("/api/soulmates", get(health_check))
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
    let address = format!("0.0.0.0:{}", env::var("PORT").unwrap_or_else(|_| "3040".to_string()));
    let listener = tokio::net::TcpListener::bind(&address).await.unwrap();
    tracing::info!("soulmates api started at {address}");
    axum::serve(listener, app).await.unwrap();
}

//whether the api is up and reaches the graph
async fn health_check(State(state): State<AppState>) -> Result<Json<serde_json::Value>, StatusCode> {
    state.graph.run(query("RETURN 1")).await.map_err(|e| {
        tracing::error!("{e}");
        StatusCode::SERVICE_UNAVAILABLE
    })?;
    Ok(Json(serde_json::json!({ "status": "ok", "site": state.site })))
}

//the request's id and its route rather than its path, so requests group by endpoint
fn request_span(req: &Request) -> Span {
    let id = req.extensions().get::<RequestId>().and_then(|id| id.header_value().to_str().ok()).unwrap_or_default();
    let route = req.extensions().get::<MatchedPath>().map_or(req.uri().path(), |p| p.as_str());
    tracing::info_span!("request", id, method = %req.method(), route)
}
