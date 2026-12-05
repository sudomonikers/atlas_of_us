//Population statistics: counts over groups of people, which pick out no one. Everyone with an account counts, apart from
//the testing personas; the people others import into their networks don't. A group under the minimum is held back
//(`people` is null), every count is rounded to the nearest 5, and each statistic has at most one filter
use axum::{
    Json,
    extract::{Path, State},
};
use neo4rs::query;
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    failure::{Answer, Failure, internal},
};

//the smallest group a count is given for
const MIN_GROUP: i64 = 20;
//every count is rounded to the nearest of this, so two answers can't be subtracted to find one person
const ROUND_TO: i64 = 5;
//how many skills a list of skills gives at most
const TOP: i64 = 25;
//how many bands a spread from 0 to 1 is cut into
const BANDS: i64 = 10;

//whether a Person `p` is counted: someone with an account, which only they have a username for, and not one of the
//testing personas, whose phones are all in the fictional +1 555-555 range
pub const COUNTED: &str = "p.username IS NOT NULL AND NOT coalesce(p.phone, '') STARTS WITH '+1555555'";

//the minimum group. A debug build reads STATS_MIN_GROUP, so the statistics can be tried against a graph with few people
pub fn min_group() -> i64 {
    #[cfg(debug_assertions)]
    if let Some(min) = std::env::var("STATS_MIN_GROUP").ok().and_then(|v| v.parse().ok()) {
        return min;
    }
    MIN_GROUP
}

//a count as it's given: rounded to the nearest 5, or held back under the minimum group
fn people(n: i64) -> Option<i64> {
    (n >= min_group()).then(|| ((n + ROUND_TO / 2) / ROUND_TO) * ROUND_TO)
}

//the rules every statistic follows, given with each so a reader knows what a null means
#[derive(Serialize)]
pub struct Privacy {
    min_group: i64,
    rounded_to: i64,
}

fn privacy() -> Privacy {
    Privacy { min_group: min_group(), rounded_to: ROUND_TO }
}

#[derive(Serialize, Deserialize)]
pub struct Named {
    pub id: String,
    pub name: String,
}

// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Population {
    people: Option<i64>,
    privacy: Privacy,
}

pub async fn population_of(state: &AppState) -> Result<Population, Failure> {
    let mut rows = state.graph.execute(query(&format!("MATCH (p:Person) WHERE {COUNTED} RETURN count(p) AS n")))
        .await.map_err(internal)?;
    let n: i64 = rows.next().await.map_err(internal)?.map(|row| row.get("n")).transpose().map_err(internal)?.unwrap_or(0);
    Ok(Population { people: people(n), privacy: privacy() })
}

pub async fn population(State(state): State<AppState>) -> Answer<Population> {
    Ok(Json(population_of(&state).await?))
}

// ---------------------------------------------------------------------------------------------------------------------
// Levels of a skill or a topic
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Level {
    rank: i64,
    name: String,
    people: Option<i64>,
}

#[derive(Serialize)]
pub struct Levels {
    #[serde(flatten)]
    of: Named,
    people: Option<i64>, //everyone at any level
    levels: Vec<Level>,
    privacy: Privacy,
}

#[derive(Deserialize)]
struct LevelRow {
    rank: i64,
    name: String,
    n: i64,
}

//people at each level of the skill or topic `id`, by the highest level each has reached in it
async fn levels(state: &AppState, label: &str, level: &str, reached: &str, id: &str) -> Result<Levels, Failure> {
    let mut rows = state.graph.execute(query(&format!("
        MATCH (s:{label} {{id: $id}})
        CALL (s) {{
            OPTIONAL MATCH (p:Person)-[:{reached}]->(l:{level})<-[:HAS_LEVEL]-(s) WHERE {COUNTED}
            WITH p, max(l.rank) AS rank WHERE p IS NOT NULL
            RETURN collect(rank) AS ranks
        }}
        RETURN s.id AS id, s.name AS name, size(ranks) AS total,
               COLLECT {{ MATCH (s)-[:HAS_LEVEL]->(l:{level}) WITH l ORDER BY l.rank
                         RETURN {{rank: l.rank, name: l.name, n: size([r IN ranks WHERE r = l.rank])}} }} AS levels
    ")).param("id", id)).await.map_err(internal)?;
    let thing = if label == "Skill" { "skill" } else { "topic" };
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| Failure::not_found(thing))?;
    let total: i64 = row.get("total").map_err(internal)?;
    let found: Vec<LevelRow> = row.get("levels").map_err(internal)?;
    Ok(Levels {
        of: Named { id: row.get("id").map_err(internal)?, name: row.get("name").map_err(internal)? },
        people: people(total),
        levels: found.into_iter().map(|l| Level { rank: l.rank, name: l.name, people: people(l.n) }).collect(),
        privacy: privacy(),
    })
}

pub async fn skill_levels_of(state: &AppState, id: &str) -> Result<Levels, Failure> {
    levels(state, "Skill", "DreyfusLevel", "ACHIEVED", id).await
}

pub async fn topic_levels_of(state: &AppState, id: &str) -> Result<Levels, Failure> {
    levels(state, "Topic", "BloomLevel", "ENGAGES_TOPIC", id).await
}

pub async fn skill_levels(State(state): State<AppState>, Path(id): Path<String>) -> Answer<Levels> {
    Ok(Json(skill_levels_of(&state, &id).await?))
}

pub async fn topic_levels(State(state): State<AppState>, Path(id): Path<String>) -> Answer<Levels> {
    Ok(Json(topic_levels_of(&state, &id).await?))
}

// ---------------------------------------------------------------------------------------------------------------------
// The skills a group of people holds
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct HeldSkill {
    id: String,
    name: String,
    people: Option<i64>,
}

#[derive(Serialize)]
pub struct SkillsHeld {
    #[serde(flatten)]
    of: Named,
    people: Option<i64>, //how many people are in the group
    skills: Vec<HeldSkill>, //the skills most of them hold, each held by at least the minimum group
    privacy: Privacy,
}

//the skills most often held by the group of people `group` matches, with `s` the thing the group is about. A group
//under the minimum gives no skills
async fn skills_held(state: &AppState, label: &str, group: &str, leave_out_s: bool, id: &str) -> Result<SkillsHeld, Failure> {
    let mut rows = state.graph.execute(query(&format!("
        MATCH (s:{label} {{id: $id}})
        CALL (s) {{
            OPTIONAL MATCH {group} WHERE {COUNTED}
            WITH collect(DISTINCT p) AS group
            RETURN group
        }}
        RETURN s.id AS id, coalesce(s.name, s.title) AS name, size(group) AS total,
               CASE WHEN size(group) < $min THEN [] ELSE COLLECT {{
                   UNWIND group AS p
                   MATCH (p)-[:ACHIEVED]->(:DreyfusLevel)<-[:HAS_LEVEL]-(o:Skill)
                   WHERE NOT ($leaveOut AND o = s)
                   WITH o, count(DISTINCT p) AS n WHERE n >= $min
                   RETURN {{id: o.id, name: o.name, n: n}} AS held ORDER BY n DESC, o.name LIMIT $top
               }} END AS skills
    "))
        .param("id", id)
        .param("min", min_group())
        .param("leaveOut", leave_out_s)
        .param("top", TOP)
    ).await.map_err(internal)?;
    let thing = if label == "Skill" { "skill" } else { "organization" };
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| Failure::not_found(thing))?;
    let total: i64 = row.get("total").map_err(internal)?;
    #[derive(Deserialize)]
    struct Held { id: String, name: String, n: i64 }
    let held: Vec<Held> = row.get("skills").map_err(internal)?;
    Ok(SkillsHeld {
        of: Named { id: row.get("id").map_err(internal)?, name: row.get("name").map_err(internal)? },
        people: people(total),
        skills: held.into_iter().map(|h| HeldSkill { id: h.id, name: h.name, people: people(h.n) }).collect(),
        privacy: privacy(),
    })
}

pub async fn skills_held_with_of(state: &AppState, id: &str) -> Result<SkillsHeld, Failure> {
    skills_held(state, "Skill", "(p:Person)-[:ACHIEVED]->(:DreyfusLevel)<-[:HAS_LEVEL]-(s)", true, id).await
}

pub async fn organization_skills_of(state: &AppState, id: &str) -> Result<SkillsHeld, Failure> {
    skills_held(state, "Organization", "(p:Person)-[:WORKED_AT]->(s)", false, id).await
}

pub async fn skills_held_with(State(state): State<AppState>, Path(id): Path<String>) -> Answer<SkillsHeld> {
    Ok(Json(skills_held_with_of(&state, &id).await?))
}

pub async fn organization_skills(State(state): State<AppState>, Path(id): Path<String>) -> Answer<SkillsHeld> {
    Ok(Json(organization_skills_of(&state, &id).await?))
}

// ---------------------------------------------------------------------------------------------------------------------
// The spread of a trait or an ability
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Band {
    from: f64,
    to: f64,
    people: Option<i64>,
}

#[derive(Serialize)]
pub struct Spread {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    people: Option<i64>, //everyone with a score on it
    bands: Vec<Band>, //from 0 to 1, in tenths
    privacy: Privacy,
}

//people in each tenth of a 0 to 1 score, for the node `match_` finds as `t`, scored by `scored`'s `value`
async fn spread(state: &AppState, match_: &str, scored: &str, key: &str, thing: &str) -> Result<Spread, Failure> {
    let mut rows = state.graph.execute(query(&format!("
        MATCH {match_}
        CALL (t) {{
            OPTIONAL MATCH (p:Person)-[y:{scored}]->(t) WHERE {COUNTED} AND y.value IS NOT NULL
            WITH collect(toInteger(floor(CASE WHEN y.value >= 1.0 THEN 0.999 ELSE y.value END * $bands))) AS bands
            RETURN bands
        }}
        RETURN t.name AS name, t.id AS id, size(bands) AS total,
               [b IN range(0, $bands - 1) | size([x IN bands WHERE x = b])] AS counts
    "))
        .param("key", key)
        .param("bands", BANDS)
    ).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| match thing {
        "ability" => Failure::not_found("ability"),
        _ => Failure::new(axum::http::StatusCode::NOT_FOUND, "There's no Big Five facet by that name, such as Assertiveness or Orderliness."),
    })?;
    let counts: Vec<i64> = row.get("counts").map_err(internal)?;
    let total: i64 = row.get("total").map_err(internal)?;
    Ok(Spread {
        name: row.get("name").map_err(internal)?,
        id: if thing == "ability" { row.get("id").map_err(internal)? } else { None },
        people: people(total),
        bands: counts.into_iter().enumerate().map(|(i, n)| Band {
            from: i as f64 / BANDS as f64,
            to: (i + 1) as f64 / BANDS as f64,
            people: people(n),
        }).collect(),
        privacy: privacy(),
    })
}

pub async fn trait_spread_of(state: &AppState, name: &str) -> Result<Spread, Failure> {
    spread(state, "(t:PersonalityTrait) WHERE toLower(t.name) = toLower($key)", "HAS_PERSONALITY_TRAIT", name, "personality trait").await
}

pub async fn ability_spread_of(state: &AppState, id: &str) -> Result<Spread, Failure> {
    spread(state, "(t:Ability {id: $key})", "HAS_ABILITY", id, "ability").await
}

pub async fn trait_spread(State(state): State<AppState>, Path(name): Path<String>) -> Answer<Spread> {
    Ok(Json(trait_spread_of(&state, &name).await?))
}

pub async fn ability_spread(State(state): State<AppState>, Path(id): Path<String>) -> Answer<Spread> {
    Ok(Json(ability_spread_of(&state, &id).await?))
}
