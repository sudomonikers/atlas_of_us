//the Atlas of Us job worker. Lambda invokes this asynchronously with one job from the api, or one event from a rule on the
//bus for a module that reacts to it. Off Lambda it's a local server that takes the same jobs and events over http
mod bedrock;
mod events;
mod ideas;
mod jobs;

use std::{env, sync::{Arc, OnceLock}};

use axum::{Json, Router, extract::State, http::StatusCode, routing::post};
use atlas_shared::graph::Graph;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tracing::Instrument;

//the operational records (atlas_shared::store), such as the accounts paid writes spend credits from, set up once when
//the worker starts
static DB: OnceLock<aws_sdk_dynamodb::Client> = OnceLock::new();

pub fn db() -> &'static aws_sdk_dynamodb::Client {
    DB.get().expect("the DynamoDB client is set up when the worker starts")
}

//an event comes wrapped by its rule with the handler it's for (infrastructure/events.tf). Anything else is a job. Each
//runs in a span named for it, which X-Ray shows inside the invocation, and how long it ran is the JobDuration metric
async fn run(graph: &Graph, payload: serde_json::Value) {
    let started = std::time::Instant::now();
    let name = match payload["handler"].as_str() {
        Some(handler) => {
            let handler = handler.to_string();
            events::handle(graph, &handler, payload["event"].clone())
                .instrument(tracing::info_span!("handler", handler = handler.as_str())).await;
            handler
        }
        None => {
            let job = payload["kind"].as_str().unwrap_or("unknown").to_string();
            jobs::handle(graph, payload).instrument(tracing::info_span!("job", job = job.as_str())).await;
            job
        }
    };
    atlas_shared::telemetry::metrics(&[("Job", &name)], &[("JobDuration", "Milliseconds", started.elapsed().as_millis() as f64)]);
}

#[tokio::main]
async fn main() {
    //logs, spans and metrics (atlas_shared::telemetry)
    atlas_shared::telemetry::init();

    let graph = Graph::new(
        env::var("NEO4J_URI").unwrap_or_else(|_| "127.0.0.1:7687".to_string()),
        env::var("NEO4J_USER").unwrap_or_else(|_| "neo4j".to_string()),
        env::var("NEO4J_PASSWORD").unwrap_or_else(|_| "neo".to_string())
    ).unwrap();
    let aws = aws_config::load_defaults(aws_config::BehaviorVersion::latest()).await;
    DB.set(atlas_shared::store::client(&aws)).expect("the DynamoDB client is set up once");

    //lambda sets AWS_LAMBDA_RUNTIME_API, otherwise run as a local server
    if env::var("AWS_LAMBDA_RUNTIME_API").is_err() {
        return serve(graph).await;
    }

    lambda_runtime::run(lambda_runtime::service_fn(|event: lambda_runtime::LambdaEvent<serde_json::Value>| {
        let graph = graph.clone();
        async move {
            run(&graph, event.payload).await;
            Ok::<(), lambda_runtime::Error>(())
        }
    })).await.unwrap();
}

//the local server, on PORT (3001 when it isn't set). The api posts each job to /jobs (JOBS_URL), and the local bus posts
//each event to /events (EVENT_BUS_URL), which runs every handler whose rule matches it. Both answer at once and the work
//runs after, at most 10 at a time, like the Lambda
#[derive(Clone)]
struct Local {
    graph: Graph,
    running: Arc<Semaphore>,
}

async fn serve(graph: Graph) {
    let local = Local { graph, running: Arc::new(Semaphore::new(10)) };
    let app = Router::new()
        .route("/jobs", post(job))
        .route("/events", post(event))
        .with_state(local);
    let address = format!("0.0.0.0:{}", env::var("PORT").unwrap_or_else(|_| "3001".to_string()));
    let listener = tokio::net::TcpListener::bind(&address).await.unwrap();
    tracing::info!("atlas-jobs is taking jobs and events at {address}");
    axum::serve(listener, app).await.unwrap();
}

fn start(local: &Local, payload: Value) {
    let local = local.clone();
    tokio::spawn(async move {
        let _permit = local.running.acquire().await;
        run(&local.graph, payload).await;
    });
}

async fn job(State(local): State<Local>, Json(job): Json<Value>) -> StatusCode {
    start(&local, job);
    StatusCode::ACCEPTED
}

async fn event(State(local): State<Local>, Json(event): Json<Value>) -> StatusCode {
    let (source, detail_type) = (event["source"].as_str().unwrap_or_default(), event["detail-type"].as_str().unwrap_or_default());
    let handlers: Vec<&str> = events::HANDLERS.iter()
        .filter(|(_, s, t)| *s == source && *t == detail_type)
        .map(|(handler, _, _)| *handler)
        .collect();
    tracing::info!(source, detail_type, ?handlers, "event");
    for handler in handlers {
        start(&local, json!({"handler": handler, "event": event}));
    }
    StatusCode::ACCEPTED
}
