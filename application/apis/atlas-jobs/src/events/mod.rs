//the Atlas event bus (infrastructure/events.tf). Every module publishes what happened to its sub-graph, and each module
//that reacts has its own rule, which invokes this worker. Events are thin: they name the nodes it happened to, and
//consumers read the graph for the rest
use atlas_shared::events::Bus;
use atlas_shared::graph::Graph;
use serde::Deserialize;
use serde_json::Value;

//one folder per event, and in it one file per module that reacts to it, matching the rule <event>-<module>
mod condition_added;
mod occupation_created;
mod skill_fill_requested;
mod skill_filled;
mod topic_fill_requested;

//an event as it arrives from a rule: the bus's envelope, with what the publisher sent in `detail`
#[derive(Deserialize)]
pub struct Event {
    source: String,
    #[serde(rename = "detail-type")]
    detail_type: String,
    detail: Value,
}

//every handler, by the source and type of the event it reacts to, matching the rules in infrastructure/events.tf. A local
//atlas-jobs runs each one an event matches, as the rules do on AWS
pub const HANDLERS: &[(&str, &str, &str)] = &[
    ("SkillFillRequested-Skills", "atlas.skills", "SkillFillRequested"),
    ("SkillFilled-Skills", "atlas.skills", "SkillFilled"),
    ("SkillFilled-Personality", "atlas.skills", "SkillFilled"),
    ("SkillFilled-Abilities", "atlas.skills", "SkillFilled"),
    ("SkillFilled-Topics", "atlas.skills", "SkillFilled"),
    ("TopicFillRequested-Topics", "atlas.topics", "TopicFillRequested"),
    ("TopicFillRequested-Quiz", "atlas.topics", "TopicFillRequested"),
    ("ConditionAdded-Abilities", "atlas.abilities", "ConditionAdded"),
    ("OccupationCreated-Abilities", "atlas.occupations", "OccupationCreated"),
    ("OccupationCreated-Topics", "atlas.occupations", "OccupationCreated"),
    ("OccupationCreated-Skills", "atlas.occupations", "OccupationCreated"),
    ("OccupationCreated-Personality", "atlas.occupations", "OccupationCreated"),
];

//every job that reacts to an event has its own rule, named <event>-<module> (infrastructure/events.tf), which names its
//handler. Events can arrive more than once, so every handler is safe to run twice. Handlers handle their own
//failures, so a bad event is logged and never retried
pub async fn handle(graph: &Graph, handler: &str, event: Value) {
    let event = match serde_json::from_value::<Event>(event) {
        Ok(event) => event,
        Err(e) => return tracing::error!("unreadable event: {e}"),
    };
    match handler {
        "SkillFillRequested-Skills" => skill_fill_requested::skills::run(graph, event.detail).await,
        "SkillFilled-Skills" => skill_filled::skills::run(graph, event.detail).await,
        "SkillFilled-Personality" => skill_filled::personality::run(graph, event.detail).await,
        "SkillFilled-Abilities" => skill_filled::abilities::run(graph, event.detail).await,
        "SkillFilled-Topics" => skill_filled::topics::run(graph, event.detail).await,
        "TopicFillRequested-Topics" => topic_fill_requested::topics::run(graph, event.detail).await,
        "TopicFillRequested-Quiz" => topic_fill_requested::quiz::run(graph, event.detail).await,
        "ConditionAdded-Abilities" => condition_added::abilities::run(graph, event.detail).await,
        "OccupationCreated-Abilities" => occupation_created::abilities::run(graph, event.detail).await,
        "OccupationCreated-Topics" => occupation_created::topics::run(graph, event.detail).await,
        "OccupationCreated-Skills" => occupation_created::skills::run(graph, event.detail).await,
        "OccupationCreated-Personality" => occupation_created::personality::run(graph, event.detail).await,
        _ => tracing::warn!(handler, source = event.source, detail_type = event.detail_type, detail = %event.detail, "no such handler"),
    }
}

//the bus handlers publish to, after the graph write each event describes. Without EVENT_BUS_URL or EVENT_BUS_NAME events
//are logged instead
pub fn bus(config: &aws_config::SdkConfig) -> Option<Bus> {
    Bus::from_env(config)
}
