//the hub's API (documentation/architecture/ADRs/hub_and_spokes.md)

//the domains, each a sub-graph of the Atlas with its own rules
mod abilities;
mod achievements;
mod occupations;
mod personality;
mod skills;
mod social;
mod topics;

//built on several domains: the profile a person shares, importing a resume, and the evidence they give
mod evidence;
mod people;
mod resume;

//the ways in: the HTTP routes by part, and the MCP server for people's agents
mod api;

//running the Atlas: signing in, settings, keys, credits, feedback and admin
mod operations;

//plumbing
mod helpers;
mod state;

use axum::{
    Json, Router,
    extract::{MatchedPath, Request},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::json;
use neo4rs::Graph;
use std::{env, io::IsTerminal, time::Duration};
use tower_http::{
    compression::CompressionLayer,
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, RequestId, SetRequestIdLayer},
    trace::TraceLayer,
};
use tracing::Span;

use atlas_shared::{bedrock, events};
use state::AppState;

#[tokio::main]
async fn main() {
    //logs go to stdout, which lambda sends to cloudwatch and kubernetes to its log collector. Readable text in a
    //terminal, and json lines everywhere else so their fields can be searched. RUST_LOG overrides the level, e.g. RUST_LOG=debug
    let logs = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()));
    if std::io::stdout().is_terminal() {
        logs.init();
    } else {
        logs.json().flatten_event(true).init();
    }

    //instantiate neo4j connector
   let graph = Graph::new(
        env::var("NEO4J_URI").unwrap_or_else(|_| "127.0.0.1:7687".to_string()),
        env::var("NEO4J_USER").unwrap_or_else(|_| "neo4j".to_string()),
        env::var("NEO4J_PASSWORD").unwrap_or_else(|_| "neo".to_string())
    ).unwrap();

    //mail and text messages live in us-east-1 (SES receiving, the mail bucket, Notify) wherever the api runs
    let mail_config = aws_config::defaults(aws_config::BehaviorVersion::latest())
        .region(aws_config::Region::new("us-east-1"))
        .load()
        .await;

    let aws = aws_config::load_defaults(aws_config::BehaviorVersion::latest()).await;

    //slow work like personality scoring goes to atlas-jobs
    let jobs = helpers::jobs::Jobs::from_env(&aws);

    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).build().unwrap();

    //credits are bought through stripe, which has what's for sale (atlas_shared::stripe)
    let stripe = env::var("STRIPE_SECRET_KEY").ok().map(|key| atlas_shared::stripe::Stripe::new(
        http.clone(),
        key,
        env::var("APP_URL").unwrap_or_else(|_| "http://localhost:5173".to_string()),
    ));

    //accounts live in a Cognito user pool (infrastructure/cognito.tf). The api can't sign anyone in without one
    let cognito = operations::auth::cognito::Cognito::new(
        env::var("COGNITO_USER_POOL_ID").expect("COGNITO_USER_POOL_ID is not set"),
        env::var("COGNITO_CLIENT_ID").expect("COGNITO_CLIENT_ID is not set"),
    ).await;

    //the operational records, such as accounts, in DynamoDB
    let db = atlas_shared::store::client(&aws);
    let auth = atlas_shared::auth::Auth::from_env(http.clone(), db.clone());

    //create state every route can grab from
    let state = AppState {
        graph,
        db,
        s3: aws_sdk_s3::Client::new(&mail_config),
        evidence_s3: atlas_shared::storage::evidence_s3().await,
        ses: aws_sdk_sesv2::Client::new(&mail_config),
        jobs,
        bus: events::Bus::from_env(&aws),
        bedrock: aws_sdk_bedrockruntime::Client::new(&aws),
        evidence_bucket: env::var("EVIDENCE_BUCKET").ok(),
        http,
        stripe,
        //Notify is set up in us-east-1, with mail (infrastructure/sms.tf)
        notify: env::var("NOTIFY_CONFIGURATION_ID").ok().map(|configuration_id| operations::auth::phone_code::Notify {
            client: aws_sdk_pinpointsmsvoicev2::Client::new(&mail_config),
            configuration_id,
        }),
        cognito,
        auth,
    };

    // build our application 
    let app = Router::new()
        //signing in, which every site sends here
        .nest("/api/auth", operations::auth::router())
        .nest("/api/atlas", api::http::atlas())
        .nest("/api/profile", api::http::profile())
        .nest("/api/instrument", api::http::instrument())
        .nest("/api/operations", operations::router(state.clone()))
        .nest("/mcp", api::mcp::router(state.clone()))
        .route("/share/{username}", get(people::shared::share_page))
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(TraceLayer::new_for_http()
            .make_span_with(request_span)
            .on_request(|req: &Request, _: &Span| {
                tracing::info!("started");
                tracing::debug!(path = req.uri().path(), "request path"); //the route hides usernames and ids, which can help when debugging
            })
            .on_response(|res: &Response, latency: Duration, _: &Span| {
                tracing::info!(status = res.status().as_u16(), latency_ms = latency.as_millis() as u64, "finished");
            }))
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
        //gzip or brotli, whichever the caller accepts. Lambda sends a compressed body on as binary
        .layer(CompressionLayer::new())
        //added after the layers so it isn't logged: load balancers and kubernetes probes hit it every few seconds
        .route("/api", get(health_check))
        .with_state(state);

    //lambda sets AWS_LAMBDA_RUNTIME_API, otherwise run as a normal server
    if env::var("AWS_LAMBDA_RUNTIME_API").is_ok() {
        lambda_http::run(app).await.unwrap();
        return;
    }

    //listen globally, on PORT when it's set, so a second copy can run beside the first
    let address = format!("0.0.0.0:{}", env::var("PORT").unwrap_or_else(|_| "3000".to_string()));
    let listener = tokio::net::TcpListener::bind(&address).await.unwrap();
    tracing::info!("Server started successfully at {address}");
    axum::serve(listener, app).await.unwrap();
}

//the request's id, kept from an x-request-id header if the caller sent one, and its route rather than its path, so
//requests group by endpoint and usernames and ids stay out of the logs. Unmatched requests log their path instead
fn request_span(req: &Request) -> Span {
    let id = req.extensions().get::<RequestId>().and_then(|id| id.header_value().to_str().ok()).unwrap_or_default();
    let route = req.extensions().get::<MatchedPath>().map_or(req.uri().path(), |p| p.as_str());
    tracing::info_span!("request", id, method = %req.method(), route)
}

async fn health_check() -> impl IntoResponse {
    let json_response = json!({
        "status": "ok",
        "message": "Api Healthy!"
    });
    Json(json_response)
}
