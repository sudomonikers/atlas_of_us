use neo4rs::Graph;

use crate::{auth::{cognito::Cognito, phone_code::Notify}, credits::stripe::Stripe, events::Bus};

//shared state every layer router can grab from
#[derive(Clone)]
pub struct AppState {
    pub graph: Graph,
    pub s3: aws_sdk_s3::Client,
    pub ses: aws_sdk_sesv2::Client,
    pub jobs: Option<(aws_sdk_lambda::Client, String)>, //atlas-jobs and its function name. None when JOBS_FUNCTION isn't set
    pub bus: Option<Bus>, //the atlas-events bus. None when EVENT_BUS_NAME isn't set
    pub bedrock: aws_sdk_bedrockruntime::Client,
    pub evidence_bucket: Option<String>, //where files people give as evidence go. None when EVIDENCE_BUCKET isn't set
    pub http: reqwest::Client, //for outside apis, such as the ontology search conditions are looked up in
    pub stripe: Option<Stripe>, //where credits are bought. None when STRIPE_SECRET_KEY isn't set
    pub notify: Option<Notify>, //texts one-time codes to phones. None when NOTIFY_CONFIGURATION_ID isn't set
    pub cognito: Cognito, //the user pool accounts live in
    // add more shared resources here later
}
