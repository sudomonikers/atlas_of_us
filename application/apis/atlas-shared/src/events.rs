//the Atlas event bus (infrastructure/events.tf). The api and atlas-jobs publish what happened to a sub-graph after
//writing it, and every job that reacts has its own rule, which invokes atlas-jobs. Events are thin: they name the nodes
//it happened to, and consumers read the graph for the rest
use std::env;

use aws_sdk_eventbridge::{error::DisplayErrorContext, types::PutEventsRequestEntry};
use serde_json::{Map, Value, json};

use crate::BoxError;

//the bus is EventBridge (EVENT_BUS_NAME) on AWS, and a local atlas-jobs (EVENT_BUS_URL) on a laptop, which runs every
//handler a rule would invoke for the event
#[derive(Clone)]
pub enum Bus {
    EventBridge { client: aws_sdk_eventbridge::Client, name: String },
    Local { http: reqwest::Client, url: String },
}

impl Bus {
    //EVENT_BUS_URL when it's set, otherwise EVENT_BUS_NAME. None when neither is set
    pub fn from_env(config: &aws_config::SdkConfig) -> Option<Self> {
        if let Ok(url) = env::var("EVENT_BUS_URL") {
            return Some(Bus::Local { http: reqwest::Client::new(), url });
        }
        env::var("EVENT_BUS_NAME").ok().map(|name| Bus::EventBridge { client: aws_sdk_eventbridge::Client::new(config), name })
    }
}

//sends one event. `detail` holds the ids of the nodes it happened to, and every event gets an eventId, its schemaVersion
//and when it occurred on top. Without a bus (neither EVENT_BUS_URL nor EVENT_BUS_NAME is set) the event is logged instead
pub async fn publish(bus: &Option<Bus>, source: &str, detail_type: &str, schema_version: u32, detail: Value) -> Result<(), BoxError> {
    let mut body = Map::from_iter([
        ("eventId".to_string(), json!(uuid::Uuid::new_v4().to_string())),
        ("schemaVersion".to_string(), json!(schema_version)),
        ("occurredAt".to_string(), json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))),
    ]);
    if let Value::Object(fields) = detail {
        body.extend(fields);
    }
    let detail = Value::Object(body).to_string();
    let Some(bus) = bus else {
        tracing::info!("there's no event bus, so this event wasn't published: {source} {detail_type} {detail}");
        return Ok(());
    };
    let (client, name) = match bus {
        Bus::EventBridge { client, name } => (client, name),
        //the event as a rule hands it on, with detail as an object
        Bus::Local { http, url } => {
            let event = json!({"source": source, "detail-type": detail_type, "detail": serde_json::from_str::<Value>(&detail)?});
            http.post(format!("{url}/events")).json(&event).send().await?.error_for_status()?;
            counted(detail_type);
            return Ok(());
        }
    };
    //the trace this is part of, which the bus hands on to the handlers its rules invoke (ADRs/observability.md)
    let entry = PutEventsRequestEntry::builder()
        .event_bus_name(name)
        .source(source)
        .detail_type(detail_type)
        .detail(detail)
        .set_trace_header(env::var("_X_AMZN_TRACE_ID").ok())
        .build();
    let sent = client.put_events().entries(entry).send().await.map_err(|e| DisplayErrorContext(e).to_string())?;
    //the call succeeds even when the bus turns the entry down, and says so per entry
    if sent.failed_entry_count() > 0 {
        let reason = sent.entries().first().and_then(|e| e.error_message()).unwrap_or("unknown");
        return Err(format!("{detail_type} wasn't published: {reason}").into());
    }
    counted(detail_type);
    Ok(())
}

//each event published is counted in the Events metric, by its detail type
fn counted(detail_type: &str) {
    crate::telemetry::metrics(&[("Event", detail_type)], &[("Events", "Count", 1.0)]);
}
