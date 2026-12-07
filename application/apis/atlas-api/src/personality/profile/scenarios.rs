//playing the scenarios and scoring them: a person's answers and progress, scoring their answers into trait scores with
//atlas-jobs, contesting the evidence scoring found, the evidence behind their scores, the traits their conditions and
//impairments can affect, and their measured traits as their profile shows them
use std::collections::HashMap;

use axum::{Extension, Json, Router, extract::{Path, State}, http::StatusCode, routing::{get, post, put}};
use neo4rs::query;
use atlas_shared::graph::Graph;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_http::request_id::RequestId;

use atlas_shared::{accounts, flags};

use crate::{personality::internal, operations::auth::AuthUser, helpers::jobs::{BoxError, queue}, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/affected-by", get(get_affected_by))
        .route("/people/{person_id}/evidence", get(list_person_evidence))
        .route("/answers", put(answer_question).delete(clear_answers))
        .route("/progress", get(get_user_scenario_progress))
        .route("/scoring", get(get_scoring).post(score_new))
        .route("/contests", post(contest_evidence))
}

//one of the logged in user's conditions, as it can affect a domain or trait
#[derive(Serialize, Deserialize)]
pub struct ConditionOn {
    id: String,
    name: String,
    severity: Option<String>,
}

//one of the logged in user's impairments, as it can affect a domain or trait
#[derive(Serialize, Deserialize)]
pub struct ImpairmentOn {
    id: String, //the body function it's in
    name: String,
    extent: String,
}

//a domain or trait, by name, with the logged in user's conditions and impairments in the ICF functions that correspond
//to it
#[derive(Serialize, Deserialize)]
pub struct AffectedBy {
    name: String,
    conditions: Vec<ConditionOn>,
    impairments: Vec<ImpairmentOn>,
}

//the domains and traits the logged in user's conditions and impairments can affect, through the ICF temperament and
//personality functions that correspond to them. A condition or impairment in a function counts for the functions it's
//part of
async fn get_affected_by(State(state): State<AppState>, user: AuthUser) -> Result<Json<Vec<AffectedBy>>, (StatusCode, String)> {
    let mut rows = state.graph.execute(query("
        MATCH (p:Person {id: $personId}), (f:BodyFunction)-[:CORRESPONDS_TO]->(t)
        WITH p, t, collect(f) AS functions
        WITH t,
             COLLECT {
                 UNWIND functions AS f
                 MATCH (p)-[h:HAS_CONDITION]->(c:Condition)-[:AFFECTS]->(:BodyFunction)-[:SUBFUNCTION_OF*0..4]->(f)
                 RETURN DISTINCT {id: c.id, name: c.name, severity: h.severity} AS c ORDER BY toLower(c.name)
             } AS conditions,
             COLLECT {
                 UNWIND functions AS f
                 MATCH (p)-[i:HAS_IMPAIRMENT]->(g:BodyFunction)-[:SUBFUNCTION_OF*0..4]->(f)
                 RETURN DISTINCT {id: g.id, name: g.name, extent: i.extent} AS i ORDER BY i.name
             } AS impairments
        WHERE size(conditions) > 0 OR size(impairments) > 0
        RETURN t.name AS name, conditions, impairments
        ORDER BY name
    ").param("personId", user.person_id)).await.map_err(internal)?;
    let mut affected = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        affected.push(row.to::<AffectedBy>().map_err(internal)?);
    }
    Ok(Json(affected))
}

#[derive(Serialize, Deserialize)]
pub struct PersonTrait {
    id: String, //the PersonalityTrait's id
    name: String,
    description: Option<String>,
    domain: String, //the PersonalityDomain's key, e.g. 'openness'
    value: f64, //how strongly the person has the trait, 0 to 1
    confidence: f64, //how much evidence the value is based on, 0 to 1
    #[serde(default)]
    answers: usize, //how many answers show the trait. Under 3 is an early read
}

//a person's personality, as their profile shows it
#[derive(Serialize, Deserialize)]
pub struct PersonPersonality {
    traits: Vec<PersonTrait>, //only the measured ones
    report: Option<serde_json::Value>, //the written report on all their traits, once they've finished every scenario
    report_at: Option<String>, //when it was last written
}

impl PersonPersonality {
    //the report's one-line summary, once there is one
    pub fn headline(&self) -> Option<&str> {
        self.report.as_ref()?["headline"].as_str()
    }

    //each measured trait as (name, domain key, value 0 to 1, how many answers show it)
    pub fn measured(&self) -> impl Iterator<Item = (&str, &str, f64, usize)> {
        self.traits.iter().map(|t| (t.name.as_str(), t.domain.as_str(), t.value, t.answers))
    }
}

//a person's measured traits and report. Says nothing about who may see them: the caller checks that
pub async fn person_personality(graph: &Graph, person_id: &str) -> Result<PersonPersonality, (StatusCode, String)> {
    let mut rows = graph.execute(query("
        MATCH (p:Person {id: $personId})
        OPTIONAL MATCH (p)-[r:HAS_PERSONALITY_TRAIT]->(t:PersonalityTrait)<-[:HAS_FACET]-(d:PersonalityDomain)
        WITH p, r, t, d ORDER BY t.name
        RETURN collect(CASE WHEN t IS NULL THEN null ELSE {
                id: t.id, name: t.name, description: t.description, domain: d.key, value: toFloat(r.value),
                confidence: toFloat(coalesce(r.confidence, 0))
            } END) AS traits, [(p)-[a:ANSWERED]->() WHERE a.scoring IS NOT NULL | a.scoring] AS scorings,
            p.personalityReport AS report, p.personalityReportAt AS report_at
    ")
        .param("personId", person_id)
    ).await.map_err(internal)?;

    let row = rows.next().await.map_err(internal)?.ok_or_else(|| internal("no personality row for the person"))?;
    let mut traits = row.get::<Vec<PersonTrait>>("traits").map_err(internal)?;
    for scoring in row.get::<Vec<String>>("scorings").map_err(internal)? {
        for s in serde_json::from_str::<Vec<Shift>>(&scoring).map_err(internal)?.into_iter().filter(|s| s.weight > 0.0) {
            if let Some(t) = traits.iter_mut().find(|t| t.name == s.r#trait) {
                t.answers += 1;
            }
        }
    }
    Ok(PersonPersonality {
        traits,
        report: row.get::<Option<String>>("report").map_err(internal)?.as_deref().map(serde_json::from_str).transpose().map_err(internal)?,
        report_at: row.get("report_at").map_err(internal)?,
    })
}

#[derive(Deserialize)]
struct EvidenceRow {
    id: String,
    scenario: String,
    question: String,
    answer: String,
    reasoning: Option<String>,
    scoring: String, //json list of Shifts, written when the person was last scored
    contests: Option<String>, //json list of the person's contests of those Shifts
}

#[derive(Serialize)]
pub struct AnswerEvidence {
    id: String, //the ANSWERED relationship's id
    scenario: String, //the scenario's title
    question: String,
    answer: String,
    reasoning: Option<String>,
    shifts: Vec<Shift>, //how this answer moved each trait the last time the person was scored
    contests: Vec<serde_json::Value>, //each contest of a shift, oldest first, as atlas-jobs writes them
}

//every scored answer and how it moved the person's traits, so they can see what went into their scores. People can only see their own
pub async fn list_person_evidence(
    State(state): State<AppState>,
    user: AuthUser,
    Path(person_id): Path<String>,
) -> Result<Json<Vec<AnswerEvidence>>, (StatusCode, String)> {
    if person_id != user.person_id {
        return Err((StatusCode::FORBIDDEN, "You can only see what went into your own personality traits.".to_string()));
    }

    //grouped by the person, so there's one row if they exist (with nothing scored, an empty list) and none if they don't
    let mut rows = state.graph.execute(query("
        MATCH (p:Person {id: $personId})
        OPTIONAL MATCH (p)-[a:ANSWERED]->(q:PersonalityScenarioQuestion)<-[:HAS_QUESTION]-(s:PersonalityScenario)
        WHERE a.scoring IS NOT NULL
        WITH p, s, q, a ORDER BY s.name, q.order
        RETURN p.id AS person_id, collect(CASE WHEN a IS NULL THEN null ELSE {
            id: a.id, scenario: s.title, question: q.prompt, answer: a.answer, reasoning: a.reasoning,
            scoring: a.scoring, contests: a.contests
        } END) AS answers
    ")
        .param("personId", person_id)
    ).await.map_err(internal)?;

    let Some(row) = rows.next().await.map_err(internal)? else {
        return Err((StatusCode::NOT_FOUND, "We couldn't find that person.".to_string()));
    };
    let answers = row.get::<Vec<EvidenceRow>>("answers").map_err(internal)?.into_iter().map(|a| Ok(AnswerEvidence {
        shifts: serde_json::from_str(&a.scoring).map_err(internal)?,
        contests: serde_json::from_str(a.contests.as_deref().unwrap_or("[]")).map_err(internal)?,
        id: a.id,
        scenario: a.scenario,
        question: a.question,
        answer: a.answer,
        reasoning: a.reasoning,
    })).collect::<Result<_, _>>()?;
    Ok(Json(answers))
}

#[derive(Serialize, Deserialize)]
pub struct ScenarioQuestion {
    id: String,
    key: String, //the prompt id in the scenario's script
    prompt: String,
}

const MAX_ANSWER_CHARS: usize = 2000;
const MAX_CONTEXT_CHARS: usize = 8000;

#[derive(Deserialize)]
pub struct AnswerPayload {
    question_id: String,
    answer: String, //the picked choice, or the whole answer when the question has no choices
    reasoning: Option<String>, //why, in the user's words
    context: String, //the story the user saw just before the question, and the choices offered, for the scorer
    #[serde(default)]
    facets: Vec<String>, //the traits the question was written to draw out
}

#[derive(Serialize, Deserialize)]
pub struct Answer {
    scenario: String,
    question_id: String,
    question_key: String,
    answer: String,
    reasoning: Option<String>,
    answered_date: String,
}

//saves the logged in user's answer, replacing any earlier answer to the same question.
//Answering the first question of a scenario starts a fresh run, so it first clears the rest of their answers to it: a
//replay down another branch would otherwise keep answers from the old run.
//Answers are scored when the person asks for it, see score_new
pub async fn answer_question(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<AnswerPayload>,
) -> Result<Json<Answer>, (StatusCode, String)> {
    let too_long = |text: &str| text.chars().count() > MAX_ANSWER_CHARS;
    if too_long(&body.answer) || body.reasoning.as_deref().is_some_and(too_long) {
        return Err((StatusCode::BAD_REQUEST, format!("Answers can be up to {MAX_ANSWER_CHARS} characters. Try shortening yours.")));
    }
    if body.context.chars().count() > MAX_CONTEXT_CHARS {
        return Err((StatusCode::BAD_REQUEST, "That question's story is too long to save. Try reloading the page.".to_string()));
    }

    //a first answer clears the old run's answers, each in its own transaction. Deleting a relationship locks the question
    //at its other end, and players share questions: one transaction locking several of them deadlocked against the
    //others when many people started the same scene at once
    tracing::debug!("answer {}: clearing an old run", user.person_id);
    state.graph.run(query("
        MATCH (p:Person {id: $personId})
        MATCH (s:PersonalityScenario)-[:HAS_QUESTION]->(q:PersonalityScenarioQuestion) WHERE q.id = $questionId
          AND NOT EXISTS { (s)-[:HAS_QUESTION]->(earlier:PersonalityScenarioQuestion) WHERE earlier.order < q.order }
        MATCH (p)-[old:ANSWERED]->(other:PersonalityScenarioQuestion)<-[:HAS_QUESTION]-(s) WHERE other <> q
        CALL (old) { DELETE old } IN TRANSACTIONS OF 1 ROW
    ")
        .param("personId", user.person_id.clone())
        .param("questionId", body.question_id.clone())
    ).await.map_err(internal)?;

    tracing::debug!("answer {}: saving", user.person_id);
    let mut rows = state.graph.execute(query("
        MATCH (p:Person {id: $personId})
        MATCH (s:PersonalityScenario)-[:HAS_QUESTION]->(q:PersonalityScenarioQuestion) WHERE q.id = $questionId
        MERGE (p)-[a:ANSWERED]->(q)
        ON CREATE SET a.id = randomUUID()
        SET a.answer = $answer, a.reasoning = $reasoning, a.context = $context, a.answeredDate = datetime(), a.scoring = null, a.contests = null,
            a.facets = $facets
        RETURN s.name AS scenario, q.id AS question_id, q.key AS question_key,
               a.answer AS answer, a.reasoning AS reasoning, toString(a.answeredDate) AS answered_date
    ")
        .param("personId", user.person_id.clone())
        .param("questionId", body.question_id)
        .param("answer", body.answer)
        .param("reasoning", body.reasoning)
        .param("context", body.context)
        .param("facets", body.facets)
    ).await.map_err(internal)?;
    let Some(row) = rows.next().await.map_err(internal)? else {
        return Err((StatusCode::NOT_FOUND, "That question doesn't exist anymore. Try reloading the page.".to_string()));
    };
    Ok(Json(row.to::<Answer>().map_err(internal)?))
}

pub async fn clear_answers(State(state): State<AppState>, user: AuthUser) -> Result<StatusCode, (StatusCode, String)> {
    state.graph.run(query("
        MATCH (p:Person {id: $personId})
        OPTIONAL MATCH (p)-[a:ANSWERED|HAS_PERSONALITY_TRAIT]->()
        DELETE a
        WITH DISTINCT p
        REMOVE p.personalityReport, p.personalityReportAt, p.personalityScoredAt
    ")
        .param("personId", user.person_id.as_str())
    ).await.map_err(internal)?;
    accounts::remove(&state.db, &user.person_id, &["personalityReportAskedAt", "personalityReportFailedAt"]).await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
pub struct Progress {
    answers: Vec<Answer>, //every question the logged in user has answered
    questions: HashMap<String, Vec<ScenarioQuestion>>, //every scenario's questions in the order they're asked, keyed by scenario name
}

pub async fn get_user_scenario_progress(State(state): State<AppState>, user: AuthUser) -> Result<Json<Progress>, (StatusCode, String)> {
    let mut rows = state.graph.execute(query("
        MATCH (p:Person)-[a:ANSWERED]->(q:PersonalityScenarioQuestion)<-[:HAS_QUESTION]-(s:PersonalityScenario)
        WHERE p.id = $personId
        RETURN s.name AS scenario, q.id AS question_id, q.key AS question_key,
               a.answer AS answer, a.reasoning AS reasoning, toString(a.answeredDate) AS answered_date
        ORDER BY s.name, q.order
    ")
        .param("personId", user.person_id.clone())
    ).await.map_err(internal)?;
    let mut answers = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        answers.push(row.to::<Answer>().map_err(internal)?);
    }
    drop(rows); //the stream holds its pooled connection until it's dropped, and the next query needs one

    let mut rows = state.graph.execute(query("
        MATCH (s:PersonalityScenario)-[:HAS_QUESTION]->(q:PersonalityScenarioQuestion)
        WITH s, q ORDER BY q.order
        RETURN s.name AS name, collect({id: q.id, key: q.key, prompt: q.prompt}) AS questions
    ")).await.map_err(internal)?;
    let mut questions = HashMap::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        questions.insert(row.get::<String>("name").map_err(internal)?, row.get("questions").map_err(internal)?);
    }
    Ok(Json(Progress { answers, questions }))
}

#[derive(Serialize)]
pub struct ScoringStatus {
    running: bool, //a scoring job for the logged in user hasn't finished yet
    unscored: i64, //how many scenarios they've finished since they were last scored
    out_of_budget: bool, //the month's bedrock budget ran out, so nothing gets scored (see infrastructure/budget.tf)
}

//a scenario (s) the person (p) has finished, by answering its last question
pub(super) const FINISHED: &str = "
    EXISTS {
        MATCH (s)-[:HAS_QUESTION]->(last:PersonalityScenarioQuestion)<-[:ANSWERED]-(p)
        WHERE NOT EXISTS { MATCH (s)-[:HAS_QUESTION]->(later:PersonalityScenarioQuestion) WHERE later.order > last.order }
    }
";

//a scenario (s) the person (p) has finished with an answer that hasn't been scored: new since they were last scored,
//or played again since
const UNSCORED: &str = "
    {FINISHED}
    AND EXISTS { MATCH (p)-[n:ANSWERED]->(:PersonalityScenarioQuestion)<-[:HAS_QUESTION]-(s) WHERE n.scoring IS NULL }
";

//whether a scoring job is running for the person, as their account says
pub(crate) async fn scoring_running(state: &AppState, person_id: &str) -> Result<bool, (StatusCode, String)> {
    let account = accounts::get(&state.db, person_id).await.map_err(internal)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "That person doesn't exist.".to_string()))?;
    Ok(accounts::job_running(&account, SCORING, STALE_JOB_MINUTES))
}

async fn scoring_status(state: &AppState, person_id: &str) -> Result<ScoringStatus, (StatusCode, String)> {
    let mut rows = state.graph.execute(query(&format!("
        MATCH (p:Person {{id: $personId}})
        RETURN COUNT {{ MATCH (s:PersonalityScenario) WHERE {unscored} }} AS unscored
    ", unscored = UNSCORED.replace("{FINISHED}", FINISHED)))
        .param("personId", person_id)
    ).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| (StatusCode::NOT_FOUND, "That person doesn't exist.".to_string()))?;
    Ok(ScoringStatus {
        running: scoring_running(state, person_id).await?,
        unscored: row.get("unscored").map_err(internal)?,
        out_of_budget: flags::is_on(&state.db, flags::BEDROCK_CUTOFF).await.map_err(internal)?,
    })
}

//whether a scoring job for the logged in user is still running, how many scenarios they've finished since they were last
//scored, and whether anything can be scored at all
pub async fn get_scoring(State(state): State<AppState>, user: AuthUser) -> Result<Json<ScoringStatus>, (StatusCode, String)> {
    Ok(Json(scoring_status(&state, &user.person_id).await?))
}

//scores the logged in user from every scenario they've finished, when they ask and something is new since they were last
//scored. Their report is its own thing, written when they ask for it (report.rs). Does nothing while a job is already
//running
pub async fn score_new(
    State(state): State<AppState>,
    user: AuthUser,
    Extension(request_id): Extension<RequestId>,
) -> Result<Json<ScoringStatus>, (StatusCode, String)> {
    let status = scoring_status(&state, &user.person_id).await?;
    if status.running {
        return Ok(Json(status));
    }
    if status.unscored == 0 {
        return Err((StatusCode::BAD_REQUEST, "There's nothing new to score. Finish a chapter first.".to_string()));
    }
    start_scoring(&state, &user.person_id, &request_id).await.map_err(internal)?;
    Ok(Json(scoring_status(&state, &user.person_id).await?))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContestKind {
    Explain, //the person explains why they answered as they did
    Wrong, //the person says the evidence misreads their answer
}

#[derive(Deserialize)]
pub struct ContestPayload {
    answer_id: String, //the ANSWERED relationship's id
    r#trait: String, //the trait whose evidence on that answer is contested
    kind: ContestKind,
    message: String,
}

//a contest of one piece of evidence, with every answer in its scene for atlas-jobs to review it against
#[derive(Serialize)]
struct ContestJob {
    person_id: String,
    request_id: String, //the request that queued it, so its logs and the job's can be found together
    answer_id: String,
    r#trait: String,
    kind: ContestKind,
    message: String,
    scene: Vec<ScoredAnswer>, //the scene's answers, ordered by question, each with its evidence and earlier contests
}

//so a run of contests can't run up the bedrock bill: how many can wait for review at once, and how many times one piece
//of evidence can be contested
const MAX_PENDING_CONTESTS: usize = 3;
const MAX_CONTESTS_PER_EVIDENCE: usize = 3;

//contests one piece of evidence on the logged in user's answer: they explain the answer, or say the evidence misread it.
//It's saved as pending on the answer, then atlas-jobs reviews it and either changes that evidence or rejects it with a reply
pub async fn contest_evidence(
    State(state): State<AppState>,
    user: AuthUser,
    Extension(request_id): Extension<RequestId>,
    Json(body): Json<ContestPayload>,
) -> Result<StatusCode, (StatusCode, String)> {
    let message = body.message.trim().to_string();
    if message.is_empty() || message.chars().count() > MAX_ANSWER_CHARS {
        return Err((StatusCode::BAD_REQUEST, format!("Tell us what you think in up to {MAX_ANSWER_CHARS} characters.")));
    }

    //the answer's evidence and contests, and every answer in its scene in the order they were asked
    let mut rows = state.graph.execute(query("
        MATCH (p:Person)-[a:ANSWERED]->(:PersonalityScenarioQuestion)<-[:HAS_QUESTION]-(s:PersonalityScenario)
        WHERE p.id = $personId AND a.id = $answerId AND a.scoring IS NOT NULL
        MATCH (s)-[:HAS_QUESTION]->(q:PersonalityScenarioQuestion)<-[each:ANSWERED]-(p)
        WITH s, a, q, each, [(p)-[other:ANSWERED]->() WHERE other.contests CONTAINS $pendingMark | other.contests] AS pending
        ORDER BY q.order
        RETURN a.scoring AS scoring, a.contests AS contests, toString(datetime()) AS now, pending, collect({
            id: each.id, scenario: s.title, prompt: q.prompt, real_life: coalesce(q.real_life, false),
            context: each.context, answer: each.answer, reasoning: each.reasoning,
            facets: each.facets,
            scoring: each.scoring, contests: each.contests
        }) AS scene
    ")
        .param("personId", user.person_id.clone())
        .param("answerId", body.answer_id.clone())
        .param("pendingMark", r#""status":"pending""#) //how a pending contest reads in the json, to find the answers holding one
    ).await.map_err(internal)?;
    let Some(row) = rows.next().await.map_err(internal)? else {
        return Err((StatusCode::NOT_FOUND, "We couldn't find that answer. Try reloading the page.".to_string()));
    };
    drop(rows); //the stream holds its pooled connection until it's dropped, and the next query needs one

    if scoring_running(&state, &user.person_id).await? {
        return Err((StatusCode::CONFLICT, "Your results are being recalculated. Try again once that's done.".to_string()));
    }
    let shifts: Vec<Shift> = serde_json::from_str(&row.get::<String>("scoring").map_err(internal)?).map_err(internal)?;
    if !shifts.iter().any(|s| s.r#trait == body.r#trait) {
        return Err((StatusCode::NOT_FOUND, "That evidence isn't there anymore. Try reloading the page.".to_string()));
    }
    let old = row.get::<Option<String>>("contests").map_err(internal)?;
    let mut contests: Vec<serde_json::Value> = serde_json::from_str(old.as_deref().unwrap_or("[]")).map_err(internal)?;
    let on_this = contests.iter().filter(|c| c["trait"] == body.r#trait.as_str()).collect::<Vec<_>>();
    if on_this.iter().any(|c| c["status"] == "pending") {
        return Err((StatusCode::CONFLICT, "We're still looking at what you said about this one.".to_string()));
    }
    if on_this.len() >= MAX_CONTESTS_PER_EVIDENCE {
        return Err((StatusCode::TOO_MANY_REQUESTS, format!("You've contested this one {MAX_CONTESTS_PER_EVIDENCE} times already, so it stays as it is.")));
    }
    //the answers holding the person's pending contests, each a json list of contests
    let pending = row.get::<Vec<String>>("pending").map_err(internal)?.iter()
        .map(|list| serde_json::from_str::<Vec<serde_json::Value>>(list).map(|list| list.iter().filter(|c| c["status"] == "pending").count()))
        .sum::<Result<usize, _>>().map_err(internal)?;
    if pending >= MAX_PENDING_CONTESTS {
        return Err((StatusCode::TOO_MANY_REQUESTS, format!("We're still looking at {pending} of your contests. Try again once they're done.")));
    }
    contests.push(json!({
        "trait": body.r#trait, "kind": body.kind, "message": message, "at": row.get::<String>("now").map_err(internal)?, "status": "pending",
    }));
    let contests = serde_json::to_string(&contests).map_err(internal)?;

    //only if the contests haven't changed since they were read, so a double click can't open two
    let mut rows = state.graph.execute(query("
        MATCH ()-[a:ANSWERED]->() WHERE a.id = $answerId AND coalesce(a.contests, '') = coalesce($old, '')
        SET a.contests = $contests
        RETURN count(a) AS saved
    ")
        .param("answerId", body.answer_id.clone())
        .param("old", old.clone())
        .param("contests", contests.clone())
    ).await.map_err(internal)?;
    let saved = rows.next().await.map_err(internal)?.map(|r| r.get::<i64>("saved")).transpose().map_err(internal)?;
    drop(rows);
    if saved != Some(1) {
        return Err((StatusCode::CONFLICT, "That answer just changed. Try reloading the page.".to_string()));
    }

    let job = ContestJob {
        person_id: user.person_id,
        request_id: request_id.header_value().to_str().unwrap_or_default().to_string(),
        answer_id: body.answer_id,
        r#trait: body.r#trait,
        kind: body.kind,
        message,
        scene: row.get("scene").map_err(internal)?,
    };
    if let Err(e) = queue(&state, "personality_contest", &job).await {
        //nothing will review it, so don't leave it pending
        state.graph.run(query("MATCH ()-[a:ANSWERED]->() WHERE a.id = $answerId AND a.contests = $contests SET a.contests = $old")
            .param("answerId", job.answer_id)
            .param("contests", contests)
            .param("old", old)
        ).await.map_err(internal)?;
        return Err(internal(e));
    }
    Ok(StatusCode::NO_CONTENT)
}

//one piece of evidence about a trait
#[derive(Serialize, Deserialize)]
struct Shift {
    r#trait: String,
    evidence: String, //what in the answer shows it
    level: f64, //where the answer puts them, 0 (the low end) to 1 (the high end), 0.5 is typical
    weight: f64, //how strongly the answer shows it, 0 to 1
}

#[derive(Serialize, Deserialize)]
struct ScoredAnswer {
    id: String, //the ANSWERED relationship's id
    scenario: String,
    prompt: String,
    real_life: bool, //the question asks about the person's own life rather than the story
    context: Option<String>, //the story the person saw just before the question
    answer: String,
    reasoning: Option<String>,
    facets: Vec<String>, //the traits the question was written to draw out
    scoring: Option<String>, //json list of the answer's Shifts. Only read for contests
    contests: Option<String>, //json list of the person's contests of the answer's Shifts
    answered: Option<String>, //when it was answered, so evidence isn't saved on an answer given again since. Only sent for scoring
}

//a job left this long is treated as finished: atlas-jobs has 15 minutes, and the queue gives a job two tries
const STALE_JOB_MINUTES: i64 = 35;
//the kind of the scoring job on the person's account, which marks it running (atlas_shared::accounts::start_job)
const SCORING: &str = "personalityScoring";

//everything atlas-jobs needs to score a person, sent whole through the queue
#[derive(Serialize)]
struct ScoringJob {
    id: String, //the job's id, which marks it running on the person's account
    person_id: String,
    request_id: String, //the request that queued it, so its logs and the job's can be found together
    answers: Vec<ScoredAnswer>, //every answer in the scenarios they've finished, ordered by scenario, then question
}

//scores the person from every answer in the scenarios they've finished, read in one call
async fn start_scoring(state: &AppState, person_id: &str, request_id: &RequestId) -> Result<(), BoxError> {
    let graph = &state.graph;
    tracing::debug!("scoring {person_id}: reading answers");
    let answers = {
        let mut rows = graph.execute(query(&format!("
            MATCH (p:Person {{id: $personId}}), (s:PersonalityScenario)
            WHERE {FINISHED}
            MATCH (p)-[a:ANSWERED]->(q:PersonalityScenarioQuestion)<-[:HAS_QUESTION]-(s)
            WITH s, q, a ORDER BY s.order, q.order
            RETURN collect({{
                id: a.id, scenario: s.title, prompt: q.prompt, real_life: coalesce(q.real_life, false),
                context: a.context, answer: a.answer, reasoning: a.reasoning,
                facets: a.facets,
                contests: a.contests, answered: toString(a.answeredDate)
            }}) AS answers
        "))
            .param("personId", person_id)
        ).await?;
        rows.next().await?.ok_or("couldn't read the person's answers")?.get::<Vec<ScoredAnswer>>("answers")?
    };

    tracing::debug!("scoring {person_id}: marking the job running");
    let Some(id) = accounts::start_job(&state.db, person_id, SCORING, STALE_JOB_MINUTES).await? else {
        return Ok(()); //one is running already
    };
    let request_id = request_id.header_value().to_str().unwrap_or_default().to_string();
    let job = ScoringJob { id, person_id: person_id.to_string(), request_id, answers };

    tracing::debug!("scoring {person_id}: queueing");
    if let Err(e) = queue(state, "personality_scoring", &job).await {
        //nothing will pick the job up, so don't leave the person locked out waiting for it
        accounts::finish_job(&state.db, person_id, SCORING, &job.id).await?;
        return Err(e);
    }
    Ok(())
}
