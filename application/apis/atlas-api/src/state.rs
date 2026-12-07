use atlas_shared::graph::Graph;

use atlas_shared::{auth::{Auth, SignedIn}, stripe::Stripe};

use crate::{operations::auth::{cognito::Cognito, phone_code::Notify}, events::Bus, helpers::jobs::Jobs};

//shared state every layer router can grab from
#[derive(Clone)]
pub struct AppState {
    pub graph: Graph,
    pub db: aws_sdk_dynamodb::Client, //the operational records (atlas_shared::store)
    pub s3: aws_sdk_s3::Client, //the mail bucket, in us-east-1
    pub evidence_s3: aws_sdk_s3::Client, //the evidence bucket's store (atlas_shared::storage)
    pub ses: aws_sdk_sesv2::Client,
    pub jobs: Option<Jobs>, //atlas-jobs. None when neither JOBS_URL nor JOBS_FUNCTION is set
    pub bus: Option<Bus>, //the atlas-events bus. None when neither EVENT_BUS_URL nor EVENT_BUS_NAME is set
    pub bedrock: aws_sdk_bedrockruntime::Client,
    pub evidence_bucket: Option<String>, //where files people give as evidence go. None when EVIDENCE_BUCKET isn't set
    pub http: reqwest::Client, //for outside apis, such as the ontology search conditions are looked up in
    pub stripe: Option<Stripe>, //where credits are bought. None when STRIPE_SECRET_KEY isn't set
    pub notify: Option<Notify>, //texts one-time codes to phones. None when NOTIFY_CONFIGURATION_ID isn't set
    pub cognito: Cognito, //the user pool accounts live in, which the api signs people in to
    pub auth: Auth, //checks the tokens people sign in with
}

impl SignedIn for AppState {
    fn auth(&self) -> &Auth {
        &self.auth
    }
}
