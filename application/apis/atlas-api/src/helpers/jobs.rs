//slow work the api hands to atlas-jobs, which Lambda runs asynchronously. Each job carries everything it needs (see
//apis/atlas-jobs/README.md)
use aws_sdk_lambda::{error::DisplayErrorContext, primitives::Blob, types::InvocationType};
use serde::Serialize;
use serde_json::json;

use crate::state::AppState;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

//where jobs go: the atlas-jobs Lambda (JOBS_FUNCTION) on AWS, or a local atlas-jobs (JOBS_URL) on a laptop
#[derive(Clone)]
pub enum Jobs {
    Lambda { client: aws_sdk_lambda::Client, function: String },
    Local { url: String },
}

impl Jobs {
    //JOBS_URL when it's set, otherwise JOBS_FUNCTION. None when neither is set
    pub fn from_env(config: &aws_config::SdkConfig) -> Option<Self> {
        if let Ok(url) = std::env::var("JOBS_URL") {
            return Some(Jobs::Local { url });
        }
        std::env::var("JOBS_FUNCTION").ok().map(|function| Jobs::Lambda { client: aws_sdk_lambda::Client::new(config), function })
    }
}

//hands a job to atlas-jobs, which runs it asynchronously, or logs it to run by hand when there's no atlas-jobs
pub async fn queue(state: &AppState, kind: &str, job: impl Serialize) -> Result<(), BoxError> {
    let body = json!({"kind": kind, "job": job}).to_string();
    match &state.jobs {
        None => tracing::info!("there's no atlas-jobs, so run this job through it by hand: {body}"),
        Some(Jobs::Lambda { client, function }) => {
            client.invoke().function_name(function).invocation_type(InvocationType::Event).payload(Blob::new(body)).send().await
                .map_err(|e| DisplayErrorContext(e).to_string())?;
        }
        Some(Jobs::Local { url }) => {
            state.http.post(format!("{url}/jobs")).header("content-type", "application/json").body(body).send().await?
                .error_for_status()?;
        }
    }
    Ok(())
}
