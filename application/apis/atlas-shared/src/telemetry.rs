//logs, spans and metrics for every crate (documentation/architecture/ADRs/observability.md).
//
//Logs go to stdout, which Lambda sends to CloudWatch: readable text in a terminal, and JSON lines everywhere else so
//their fields can be searched. RUST_LOG overrides the level, such as RUST_LOG=debug.
//
//Spans go to X-Ray when Lambda traces the function, which runs the X-Ray daemon beside it (AWS_XRAY_DAEMON_ADDRESS) and
//gives each invocation its trace in _X_AMZN_TRACE_ID. Each span is a subsegment of the invocation: the request, job or
//handler spans, each graph query (crate::graph), and the span the AWS SDK opens for each call.
//
//Metrics are log lines in CloudWatch's Embedded Metric Format, which CloudWatch turns into metrics in the AtlasOfUs
//namespace as it takes in the logs.
use std::{
    env,
    io::IsTerminal,
    net::UdpSocket,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Map, Value, json};
use tracing::{
    Level, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};
use tracing_subscriber::{
    EnvFilter, Layer,
    filter::{LevelFilter, Targets},
    layer::{Context, SubscriberExt},
    registry::LookupSpan,
    util::SubscriberInitExt,
};

const NAMESPACE: &str = "AtlasOfUs";

//sets up the logs, and the spans' trip to X-Ray when the function is traced. Called first thing in each crate's main
pub fn init() {
    let level = EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    let logs = tracing_subscriber::fmt::layer();
    let logs = if std::io::stdout().is_terminal() { logs.boxed() } else { logs.json().flatten_event(true).boxed() };
    //our own spans, and the debug span the AWS SDK opens around each call. The Lambda runtime's span is the invocation,
    //which Lambda already sends
    let traced = Targets::new()
        .with_default(Level::INFO)
        .with_target("aws_sdk_", Level::DEBUG)
        .with_target("lambda_runtime", LevelFilter::OFF)
        .with_target("lambda_http", LevelFilter::OFF);
    tracing_subscriber::registry()
        .with(logs.with_filter(level))
        .with(XRay::from_env().map(|xray| xray.with_filter(traced)))
        .init();
}

//one metric, or several with the same dimensions, as a log line CloudWatch reads: `values` are each metric's name, unit
//(Count, Milliseconds, ...) and value
pub fn metrics(dimensions: &[(&str, &str)], values: &[(&str, &str, f64)]) {
    let names: Vec<&str> = dimensions.iter().map(|(name, _)| *name).collect();
    let mut line = Map::from_iter([("_aws".to_string(), json!({
        "Timestamp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64,
        "CloudWatchMetrics": [{
            "Namespace": NAMESPACE,
            "Dimensions": [names],
            "Metrics": values.iter().map(|(name, unit, _)| json!({"Name": name, "Unit": unit})).collect::<Vec<_>>(),
        }],
    }))]);
    for (name, value) in dimensions {
        line.insert(name.to_string(), json!(value));
    }
    for (name, _, value) in values {
        line.insert(name.to_string(), json!(value));
    }
    //the function it came from, to search the logs by
    if let Ok(function) = env::var("AWS_LAMBDA_FUNCTION_NAME") {
        line.insert("function".to_string(), json!(function));
    }
    println!("{}", Value::Object(line));
}

//a response with a 5xx status, counted in the ServerErrors metric by the function that answered (local off Lambda)
pub fn server_error() {
    let service = env::var("AWS_LAMBDA_FUNCTION_NAME").unwrap_or_else(|_| "local".to_string());
    metrics(&[("Service", &service)], &[("ServerErrors", "Count", 1.0)]);
}

//sends each span to the X-Ray daemon as a subsegment, when it closes
struct XRay {
    socket: UdpSocket,
    daemon: String,
}

impl XRay {
    //the daemon's address is host:port, or "tcp:host:port udp:host:port" with the udp one taking spans
    fn from_env() -> Option<Self> {
        let address = env::var("AWS_XRAY_DAEMON_ADDRESS").ok()?;
        let daemon = address.split_whitespace()
            .find_map(|part| part.strip_prefix("udp:"))
            .unwrap_or(&address)
            .to_string();
        let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.set_nonblocking(true).ok()?;
        Some(XRay { socket, daemon })
    }

    fn send(&self, subsegment: &Value) {
        let packet = format!("{{\"format\": \"json\", \"version\": 1}}\n{subsegment}");
        if let Err(e) = self.socket.send_to(packet.as_bytes(), &self.daemon) {
            eprintln!("couldn't send a span to X-Ray: {e}");
        }
    }
}

//a span on its way to X-Ray: its trace, its id, the subsegment or invocation it's inside, and its fields
struct Subsegment {
    trace: String,
    id: String,
    parent: String,
    start: f64,
    fields: Map<String, Value>,
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for XRay {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(id) else { return };
        //inside the nearest span that's going to X-Ray, or the invocation when it's the first
        let inside = span.scope().skip(1).find_map(|outer| {
            outer.extensions().get::<Subsegment>().map(|s| (s.trace.clone(), s.id.clone()))
        });
        let Some((trace, parent)) = inside.or_else(invocation) else { return };
        let mut fields = Fields(Map::new());
        attrs.record(&mut fields);
        span.extensions_mut().insert(Subsegment { trace, id: new_id(), parent, start: now(), fields: fields.0 });
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(id)
            && let Some(subsegment) = span.extensions_mut().get_mut::<Subsegment>()
        {
            let mut fields = Fields(std::mem::take(&mut subsegment.fields));
            values.record(&mut fields);
            subsegment.fields = fields.0;
        }
    }

    fn on_close(&self, id: Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(&id) else { return };
        let Some(subsegment) = span.extensions_mut().remove::<Subsegment>() else { return };
        self.send(&document(span.name(), subsegment));
    }
}

//the span as X-Ray takes it. An AWS call is named by its service and a graph query as Neo4j, so each is its own node on
//the service map. A request's route, method and status are annotations, so traces can be searched by them
fn document(name: &str, subsegment: Subsegment) -> Value {
    let Subsegment { trace, id, parent, start, fields } = subsegment;
    let mut document = json!({
        "type": "subsegment",
        "trace_id": trace,
        "id": id,
        "parent_id": parent,
        "start_time": start,
        "end_time": now(),
        "name": clean(name),
    });
    if let Some(service) = fields.get("rpc.service").and_then(Value::as_str) {
        document["name"] = json!(clean(service));
        document["namespace"] = json!("aws");
        document["aws"] = json!({"operation": fields.get("rpc.method")});
    } else if name == "Neo4j" {
        document["namespace"] = json!("remote");
    }
    let annotations: Map<String, Value> = ["route", "method", "status", "job", "handler"].iter()
        .filter_map(|key| fields.get(*key).map(|value| (key.to_string(), value.clone())))
        .collect();
    if !annotations.is_empty() {
        document["annotations"] = Value::Object(annotations);
    }
    match fields.get("status").and_then(Value::as_u64) {
        Some(500..) => document["fault"] = json!(true),
        Some(400..) => document["error"] = json!(true),
        _ => {}
    }
    if fields.get("error") == Some(&json!(true)) {
        document["fault"] = json!(true);
    }
    document["metadata"] = json!({"default": fields});
    document
}

//the invocation's trace and segment, when Lambda samples it
fn invocation() -> Option<(String, String)> {
    let header = env::var("_X_AMZN_TRACE_ID").ok()?;
    let (mut root, mut parent, mut sampled) = (None, None, false);
    for part in header.split(';') {
        match part.split_once('=') {
            Some(("Root", value)) => root = Some(value.to_string()),
            Some(("Parent", value)) => parent = Some(value.to_string()),
            Some(("Sampled", value)) => sampled = value == "1",
            _ => {}
        }
    }
    if !sampled {
        return None;
    }
    Some((root?, parent?))
}

//X-Ray's ids are 16 hex digits
fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..16].to_string()
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

//names keep to the letters, digits and punctuation X-Ray allows, up to 200 characters
fn clean(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || " _.:/%&#=+\\-@".contains(c) { c } else { '_' })
        .take(200)
        .collect()
}

//a span's fields as JSON
struct Fields(Map<String, Value>);

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0.insert(field.name().to_string(), json!(format!("{value:?}")));
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_string(), json!(value));
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.0.insert(field.name().to_string(), json!(value));
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.insert(field.name().to_string(), json!(value));
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.0.insert(field.name().to_string(), json!(value));
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.0.insert(field.name().to_string(), json!(value));
    }
}
