//slow work the api hands to atlas-jobs. Each job carries everything it needs
use atlas_shared::graph::Graph;
use serde::Deserialize;
use serde_json::Value;

pub mod personality_contest;
pub mod personality_report;
pub mod personality_scoring;
pub mod abilities_summary;
pub mod overall_summary;
pub mod resume_import;
pub mod social_import;
pub mod usage_report;

//every kind of job, as the api sends it: {"kind": "personality_scoring", "job": {...}}
#[derive(Deserialize)]
#[serde(tag = "kind", content = "job", rename_all = "snake_case")]
enum Job {
    PersonalityScoring(personality_scoring::ScoringJob),
    PersonalityContest(personality_contest::ContestJob),
    PersonalityReport(personality_report::ReportJob),
    AbilitiesSummary(abilities_summary::SummaryJob),
    OverallSummary(overall_summary::SummaryJob),
    ResumeImport(resume_import::ImportJob),
    SocialImport(social_import::ImportJob),
    UsageReport(usage_report::ReportJob),
}

//handlers are picked by kind. Jobs handle their own failures, so a bad one is logged and never retried
pub async fn handle(graph: &Graph, job: Value) {
    match serde_json::from_value::<Job>(job) {
        Ok(Job::PersonalityScoring(job)) => personality_scoring::run(graph, job).await,
        Ok(Job::PersonalityContest(job)) => personality_contest::run(graph, job).await,
        Ok(Job::PersonalityReport(job)) => personality_report::run(graph, job).await,
        Ok(Job::AbilitiesSummary(job)) => abilities_summary::run(graph, job).await,
        Ok(Job::OverallSummary(job)) => overall_summary::run(graph, job).await,
        Ok(Job::ResumeImport(job)) => resume_import::run(graph, job).await,
        Ok(Job::SocialImport(job)) => social_import::run(graph, job).await,
        Ok(Job::UsageReport(job)) => usage_report::run(graph, job).await,
        Err(e) => tracing::error!("unreadable job: {e}"),
    }
}

//marks a paid write failed and gives back the credit spent on it, once. `feature` is its name on the person's account,
//such as abilitiesSummary (atlas_shared::accounts). A failure to mark it is logged
pub async fn failed(person_id: &str, feature: &str) {
    if let Err(e) = atlas_shared::accounts::fail(crate::db(), person_id, feature).await {
        tracing::error!(person_id, feature, "couldn't mark the write failed: {e}");
    }
}

//marks a paid write done, so the credit spent on it stays spent. A failure to mark it is logged
pub async fn done(person_id: &str, feature: &str) {
    if let Err(e) = atlas_shared::accounts::done(crate::db(), person_id, feature).await {
        tracing::error!(person_id, feature, "couldn't mark the write done: {e}");
    }
}
