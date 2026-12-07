//Measurements: the tests and readings that show where a person stands on an ability, each with its norms. A reading's
//percentile is worked out from the norms for the person's sex and age when it's read. The Atlas's own tests are
//compared with Atlas users, see community.rs, and the test of typed answers is scored in ideas.rs. A person records
//readings through profile/readings.rs. See documentation/architecture/abilities.md
mod community;
mod ideas;
mod list;
pub(super) mod norms;

use axum::{Router, http::StatusCode};
use chrono::{Datelike, NaiveDate, Utc};
use neo4rs::query;
use serde::{Deserialize, Serialize};

use crate::{
    abilities::{bad, internal, profile::standing},
    state::AppState,
};

use norms::Norm;

pub(super) use community::renorm;

//the sex a person (p) is compared with, male or female, from their answer to the Sex characteristic in the
//Characteristics graph. null, with no answer, compares them with everyone
pub const SEX: &str = r#"toLower(COLLECT { MATCH (p)-[s:HAS_CHARACTERISTIC]->(:Characteristic {name: "Sex"}) RETURN s.value }[0])"#;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(list::router())
        .merge(ideas::router())
}

//the group of people a reading is compared with
#[derive(Serialize)]
pub struct ComparedWith {
    pub(super) sex: String, //male, female or all
    pub(super) age_from: i64,
    pub(super) age_to: Option<i64>,
}

//one reading of a measurement, with where it sits among people of the same sex and age when they took it
#[derive(Serialize)]
pub struct Reading {
    pub(super) id: String,
    pub(super) value: f64,
    pub(super) measured_on: String, //YYYY-MM-DD
    pub(super) percentile: Option<f64>, //the share of people, 0 to 100, with a lower value. None when there's no norm for their age
    pub(super) compared_with: Option<ComparedWith>,
}

//a measurement, with the logged in user's readings of it, newest first
#[derive(Serialize)]
pub struct Measurement {
    id: String,
    name: String,
    unit: String,
    better: String, //higher, lower or neither
    group: String,  //Body, Vitals, Fitness, Senses, Reflexes or Reasoning
    description: String,
    min: f64, //the lowest and highest readings that can be recorded
    max: f64,
    abilities: Vec<String>, //the abilities it shows
    parts: Vec<String>,     //the ids of the body parts it's a reading of
    test: Option<String>, //home for a test the person does themselves, or the test the app runs
    timer: Option<i64>, //for a home test of how many in a set time, the seconds to count down
    protocol: Vec<String>, //the steps of a home test
    source: Option<String>, //where its norms come from
    atlas_norms: bool, //whether it's compared with Atlas users rather than published norms
    confidence: f64, //how much a reading says about the abilities it shows, 0 to 1
    ages: Option<Ages>, //the ages it has norms for. None when it has none
    readings: Vec<Reading>,
}

#[derive(Serialize)]
pub struct Ages {
    from: i64,
    to: Option<i64>, //None when the oldest band has no top
}

#[derive(Serialize)]
pub struct Measurements {
    measurements: Vec<Measurement>,
}

#[derive(Deserialize)]
pub(super) struct RawReading {
    id: String,
    value: f64,
    measured_on: String,
}

#[derive(Deserialize)]
pub(super) struct Row {
    pub(super) sex: Option<String>, //the sex they're compared with, male or female, or None for everyone
    pub(super) birthday: Option<String>,
    pub(super) id: String,
    pub(super) name: String,
    pub(super) unit: String,
    pub(super) better: String,
    pub(super) group: String,
    pub(super) description: String,
    pub(super) min: f64,
    pub(super) max: f64,
    pub(super) abilities: Vec<String>,
    pub(super) parts: Vec<String>,
    pub(super) test: Option<String>,
    pub(super) timer: Option<i64>,
    pub(super) protocol: Vec<String>,
    pub(super) source: Option<String>,
    pub(super) atlas_norms: bool,
    pub(super) confidence: f64,
    pub(super) readings: Vec<RawReading>,
    pub(super) norms: Vec<Norm>,
}

//whole years from a birthday to a date
pub(super) fn age_on(birthday: NaiveDate, on: NaiveDate) -> i64 {
    let years = (on.year() - birthday.year()) as i64;
    if (on.month(), on.day()) < (birthday.month(), birthday.day()) { years - 1 } else { years }
}

pub(super) fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

//a reading with its percentile against the norm for the person's sex and age on the day
pub(super) fn reading(raw: RawReading, norms: &[Norm], sex: Option<&str>, birthday: Option<NaiveDate>) -> Reading {
    let norm = birthday.zip(date(&raw.measured_on)).and_then(|(b, on)| norms::pick(norms, sex, age_on(b, on)));
    Reading {
        percentile: norm.map(|n| norms::percentile(n, raw.value)),
        compared_with: norm.map(|n| ComparedWith { sex: n.sex.clone(), age_from: n.age_from, age_to: n.age_to }),
        id: raw.id,
        value: raw.value,
        measured_on: raw.measured_on,
    }
}

const MEASUREMENTS: &str = "
    MATCH (p:Person {id: $personId}), (m:Measurement)
    WHERE $id IS NULL OR m.id = $id
    RETURN {SEX} AS sex, toString(p.birthday) AS birthday,
           m.id AS id, m.name AS name, m.unit AS unit, m.better AS better, m.group AS group, m.description AS description,
           m.min AS min, m.max AS max, m.test AS test, m.timer AS timer, coalesce(m.protocol, []) AS protocol, m.source AS source,
           coalesce(m.atlasNorms, false) AS atlas_norms, coalesce(m.confidence, 0.0) AS confidence,
           COLLECT { MATCH (m)-[:MEASURES]->(a:Ability) RETURN a.name ORDER BY a.name } AS abilities,
           COLLECT { MATCH (m)-[:MEASURES]->(b:BodyPart) RETURN b.id } AS parts,
           COLLECT {
               MATCH (p)-[r:HAS_MEASUREMENT]->(m)
               WITH r ORDER BY r.measuredOn DESC, r.recordedAt DESC
               RETURN {id: r.id, value: r.value, measured_on: toString(r.measuredOn)}
           } AS readings,
           COLLECT {
               MATCH (m)-[:HAS_NORM]->(n:MeasurementNorm)
               RETURN {sex: n.sex, age_from: n.ageFrom, age_to: n.ageTo, percentiles: n.percentiles, values: n.values}
           } AS norms
    ORDER BY m.name
";

pub(super) async fn rows(state: &AppState, person_id: &str, id: Option<&str>) -> Result<Vec<Row>, (StatusCode, String)> {
    let mut result = state.graph.execute(query(&MEASUREMENTS.replace("{SEX}", SEX)).param("personId", person_id).param("id", id)).await.map_err(internal)?;
    let mut rows = Vec::new();
    while let Some(row) = result.next().await.map_err(internal)? {
        rows.push(row.to::<Row>().map_err(internal)?);
    }
    Ok(rows)
}


//records a reading, with the answers it was scored from for a test of typed answers, and returns it with its
//percentile. A test compared with Atlas users has its norms worked out again first, and the person's abilities are
//worked out again, since it may show one, and returned with it
pub(super) async fn record(state: &AppState, person_id: &str, id: &str, value: f64, measured_on: &str, answers: &[String]) -> Result<(Reading, Vec<standing::Ability>), (StatusCode, String)> {
    let row = rows(state, person_id, Some(id)).await?.into_iter().next()
        .ok_or_else(|| (StatusCode::NOT_FOUND, "That measurement doesn't exist.".to_string()))?;
    if !value.is_finite() || value < row.min || value > row.max {
        return Err((StatusCode::BAD_REQUEST, format!("Enter a {} between {} and {} {}.", row.name.to_lowercase(), row.min, row.max, row.unit)));
    }
    let measured_on = date(measured_on).ok_or_else(|| bad("That doesn't look like a valid date."))?;
    if measured_on > Utc::now().date_naive() {
        return Err(bad("The date can't be in the future."));
    }
    let birthday = row.birthday.as_deref().and_then(date);
    if birthday.is_some_and(|b| measured_on < b) {
        return Err(bad("The date can't be before you were born."));
    }

    let mut created = state.graph.execute(query("
        MATCH (p:Person {id: $personId}), (m:Measurement {id: $id})
        CREATE (p)-[r:HAS_MEASUREMENT {id: randomUUID(), value: $value, measuredOn: date($measuredOn), recordedAt: datetime()}]->(m)
        SET r.answers = CASE WHEN size($answers) > 0 THEN $answers END
        RETURN r.id AS id
    ")
        .param("personId", person_id)
        .param("id", id)
        .param("value", value)
        .param("measuredOn", measured_on.to_string())
        .param("answers", answers.to_vec())
    ).await.map_err(internal)?;
    let reading_id: String = created.next().await.map_err(internal)?.ok_or_else(|| internal("the reading wasn't created"))?.get("id").map_err(internal)?;
    drop(created); //the stream holds its pooled connection until it's dropped, and the next query needs one
    let norms = if row.atlas_norms {
        community::renorm(state, id).await?;
        rows(state, person_id, Some(id)).await?.into_iter().next().map_or(row.norms, |r| r.norms)
    } else {
        row.norms
    };
    let abilities = standing::refresh(state, person_id).await?;
    let raw = RawReading { id: reading_id, value, measured_on: measured_on.to_string() };
    Ok((reading(raw, &norms, row.sex.as_deref(), birthday), abilities))
}
