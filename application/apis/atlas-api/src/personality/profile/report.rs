//the written report on all of a person's traits, at the top of My Personality and on their profile. It's its own thing,
//apart from scoring: written only when the person asks for it, once they've finished and been scored on every scenario,
//by atlas-jobs' personality_report job. Scoring or an accepted contest changes their scores after it's written, which
//makes it stale, so they can ask for it again. See "Report" in documentation/architecture/personality.md
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use neo4rs::query;
use serde::Serialize;

use crate::{operations::auth::AuthUser, operations::credits::{failed, spend, work}, helpers::jobs::queue, state::AppState};

use super::scenarios::{FINISHED, scoring_running};
use crate::personality::internal;

pub fn router() -> Router<AppState> {
    Router::new().route("/report", get(get_report).post(ask))
}

//how long a report asked for is taken to be on its way. A job that hasn't written it by then has failed
const WRITING_MINUTES: i64 = 5;

//the report's properties on the Person, which credits are spent and given back by
const FEATURE: &str = "personalityReport";

struct Kept {
    report: Option<String>,
    written_at: Option<String>,
    stale: bool,
    writing: bool,
    asked: bool, //whether it was asked for since it was last written
    enough: bool,
    scoring: bool,
}

//the report as it's kept on the person, and whether they can have one, with where its writing is from their account.
//Stale once their scores were worked out after it was written. Enough once they've finished every scenario and every
//answer is scored
async fn kept(state: &AppState, person_id: &str) -> Result<Kept, (StatusCode, String)> {
    let mut rows = state.graph.execute(query(&format!("
        MATCH (p:Person {{id: $personId}})
        WITH p, coalesce(datetime(p.personalityReportAt), datetime({{year: 1}})) AS written
        RETURN p.personalityReport AS report, p.personalityReportAt AS written_at,
               coalesce(p.personalityScoredAt > written, false) AS stale,
               NOT EXISTS {{ MATCH (s:PersonalityScenario) WHERE NOT ({FINISHED}) }}
                   AND NOT EXISTS {{ MATCH (p)-[a:ANSWERED]->() WHERE a.scoring IS NULL }} AS enough
    "))
        .param("personId", person_id)
    ).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "That person doesn't exist.".to_string()))?;
    let written_at: Option<String> = row.get("written_at").map_err(internal)?;
    let written = written_at.as_deref().and_then(|at| at.parse().ok());
    let work = work(state, person_id, FEATURE, written, WRITING_MINUTES).await?;
    Ok(Kept {
        report: row.get("report").map_err(internal)?,
        stale: row.get("stale").map_err(internal)?,
        enough: row.get("enough").map_err(internal)?,
        scoring: scoring_running(state, person_id).await?,
        written_at,
        writing: work.writing,
        asked: work.asked,
    })
}

//the report, and where it's at
#[derive(Serialize)]
pub struct ReportState {
    report: Option<serde_json::Value>, //headline, overview, domains, strengths and watch_outs
    written_at: Option<String>,
    stale: bool, //whether their scores have changed since it was written
    writing: bool, //whether it's being written now
    failed: bool, //whether the last one asked for couldn't be written
    enough: bool, //whether they've finished and been scored on every scenario, and no scoring is running
}

fn report_state(kept: Kept) -> Result<ReportState, (StatusCode, String)> {
    Ok(ReportState {
        report: kept.report.as_deref().map(serde_json::from_str).transpose().map_err(internal)?,
        failed: kept.asked && !kept.writing,
        stale: kept.stale,
        writing: kept.writing,
        written_at: kept.written_at,
        enough: kept.enough && !kept.scoring,
    })
}

//the logged in user's report, and where it's at
pub(crate) async fn get_report(State(state): State<AppState>, user: AuthUser) -> Result<Json<ReportState>, (StatusCode, String)> {
    Ok(Json(report_state(kept(&state, &user.person_id).await?)?))
}

//what atlas-jobs' personality_report job is sent
#[derive(Serialize)]
struct ReportJob<'a> {
    person_id: &'a str,
}

//asks for the logged in user's report to be written, for a credit, unless it's being written already or it's up to date
async fn ask(State(state): State<AppState>, user: AuthUser) -> Result<Json<ReportState>, (StatusCode, String)> {
    let current = kept(&state, &user.person_id).await?;
    if current.scoring {
        return Err((StatusCode::BAD_REQUEST, "I'm still scoring your answers. Ask again once that's done.".to_string()));
    }
    if !current.enough {
        return Err((StatusCode::BAD_REQUEST, "Finish every chapter and have me score them first, and I'll write it up.".to_string()));
    }
    if current.writing || (current.report.is_some() && !current.stale) {
        return Ok(Json(report_state(current)?));
    }

    let person = user.person_id.as_str();
    spend(&state, person, FEATURE).await?;
    if let Err(e) = queue(&state, "personality_report", ReportJob { person_id: person }).await {
        tracing::error!("couldn't queue the personality report: {e}");
        failed(&state, person, FEATURE).await?;
    }
    Ok(Json(report_state(kept(&state, person).await?)?))
}
