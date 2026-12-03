//Reference data: the Atlas's occupations, skills, topics, abilities and organizations, as /v1 returns them. These are
//the data API's own reads and shapes, which change only with a new version of /v1
use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use neo4rs::query;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    failure::{Answer, Failure, internal},
    lucene, stats,
};

//how many results a search gives, from how many candidates each index offers
const RESULTS: usize = 10;
const CANDIDATES: i64 = 20;
//how close something has to be to be found by meaning, as the vector indexes score it ((1 + cosine) / 2)
const MIN_SCORE: f64 = 0.6;
//reciprocal rank fusion's constant: higher values flatten the difference between ranks
const RRF_K: f64 = 60.0;
const MAX_SEARCH: usize = 200;

#[derive(Deserialize, JsonSchema)]
pub struct Search {
    /// What to search for, in a few words
    pub q: String,
}

//one of the things a search finds
#[derive(Serialize, Deserialize, JsonSchema)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

//what each kind of thing is searched by: its full-text index, its vector index, and how its name and description read
pub struct Searchable {
    label: &'static str,
    names: &'static str,
    vectors: &'static str,
    name: &'static str,
}

pub const SKILLS: Searchable = Searchable { label: "Skill", names: "skill_names", vectors: "skill_vector", name: "n.name" };
pub const TOPICS: Searchable = Searchable { label: "Topic", names: "topic_names", vectors: "topic_vector", name: "n.name" };
pub const OCCUPATIONS: Searchable = Searchable { label: "Occupation", names: "occupation_titles", vectors: "occupation_vector", name: "n.title" };

//the closest matches to what was typed, by name and by meaning, fused by reciprocal rank
pub async fn search(state: &AppState, what: &Searchable, typed: &str) -> Result<Vec<Found>, Failure> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err(Failure::new(StatusCode::BAD_REQUEST, "Add what to search for, as ?q=..."));
    }
    if typed.chars().count() > MAX_SEARCH {
        return Err(Failure::new(StatusCode::BAD_REQUEST, format!("A search can be up to {MAX_SEARCH} characters.")));
    }
    let mut ranked: Vec<Vec<String>> = Vec::new();
    if let Some(lucene) = lucene::query(typed) {
        let mut rows = state.graph.execute(query(&format!(
            "CALL db.index.fulltext.queryNodes('{}', $lucene, {{limit: $limit}}) YIELD node RETURN node.id AS id", what.names
        )).param("lucene", lucene).param("limit", CANDIDATES)).await.map_err(internal)?;
        ranked.push(ids(&mut rows).await?);
    }
    //by meaning too, when the embedding can be made
    match atlas_shared::bedrock::embed(&state.bedrock, typed).await {
        Ok(vector) => {
            let mut rows = state.graph.execute(query(&format!(
                "CALL db.index.vector.queryNodes('{}', $k, $vector) YIELD node, score WHERE score >= $min RETURN node.id AS id", what.vectors
            )).param("k", CANDIDATES).param("vector", vector).param("min", MIN_SCORE)).await.map_err(internal)?;
            ranked.push(ids(&mut rows).await?);
        }
        Err(e) => tracing::error!("couldn't embed the search, searching by name only: {e}"),
    }
    let mut scores: HashMap<String, f64> = HashMap::new();
    for list in &ranked {
        for (rank, id) in list.iter().enumerate() {
            *scores.entry(id.clone()).or_default() += 1.0 / (RRF_K + rank as f64 + 1.0);
        }
    }
    let mut best: Vec<(String, f64)> = scores.into_iter().collect();
    best.sort_by(|a, b| b.1.total_cmp(&a.1));
    let best: Vec<String> = best.into_iter().take(RESULTS).map(|(id, _)| id).collect();

    let mut rows = state.graph.execute(query(&format!("
        UNWIND range(0, size($ids) - 1) AS i
        MATCH (n:{label} {{id: $ids[i]}})
        RETURN n.id AS id, {name} AS name, n.description AS description
        ORDER BY i
    ", label = what.label, name = what.name)).param("ids", best)).await.map_err(internal)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        found.push(row.to::<Found>().map_err(internal)?);
    }
    Ok(found)
}

async fn ids(rows: &mut neo4rs::DetachedRowStream) -> Result<Vec<String>, Failure> {
    let mut ids = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        ids.push(row.get("id").map_err(internal)?);
    }
    Ok(ids)
}

pub async fn search_skills(State(state): State<AppState>, Query(q): Query<Search>) -> Answer<Vec<Found>> {
    Ok(Json(search(&state, &SKILLS, &q.q).await?))
}

pub async fn search_topics(State(state): State<AppState>, Query(q): Query<Search>) -> Answer<Vec<Found>> {
    Ok(Json(search(&state, &TOPICS, &q.q).await?))
}

pub async fn search_occupations(State(state): State<AppState>, Query(q): Query<Search>) -> Answer<Vec<Found>> {
    Ok(Json(search(&state, &OCCUPATIONS, &q.q).await?))
}

// ---------------------------------------------------------------------------------------------------------------------
// Skills
// ---------------------------------------------------------------------------------------------------------------------

//something a level needs: a level of another skill or topic (`rank`), or an ability or trait (`level`, 0 to 1), with how
//much it matters (`strength`, 0 to 1)
#[derive(Serialize, Deserialize)]
pub struct Needs {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<f64>,
    pub strength: Option<f64>,
}

#[derive(Serialize, Deserialize)]
pub struct SkillLevel {
    pub rank: i64, //1 (Novice) to 5 (Expert)
    pub name: String,
    pub description: Option<String>,
    pub observable_signs: Option<Vec<String>>,
    pub skills: Vec<Needs>,
    pub topics: Vec<Needs>,
    pub abilities: Vec<Needs>,
    pub traits: Vec<Needs>,
}

#[derive(Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub aliases: Vec<String>,
    pub status: String, //stub until the Atlas has worked out its levels, then filled
    pub broader: Vec<Found>,
    pub levels: Vec<SkillLevel>,
}

pub async fn skill(state: &AppState, id: &str) -> Result<Skill, Failure> {
    let mut rows = state.graph.execute(query("
        MATCH (s:Skill {id: $id})
        RETURN s.id AS id, s.name AS name, s.description AS description, coalesce(s.aliases, []) AS aliases,
               coalesce(s.status, 'stub') AS status,
               COLLECT { MATCH (s)-[:SPECIALIZATION_OF]->(b:Skill) RETURN {id: b.id, name: b.name, description: b.description} AS b ORDER BY b.name } AS broader,
               COLLECT {
                   MATCH (s)-[:HAS_LEVEL]->(l:DreyfusLevel)
                   WITH l ORDER BY l.rank
                   RETURN {
                       rank: l.rank, name: l.name, description: l.description, observable_signs: l.observableSigns,
                       skills: COLLECT { MATCH (l)-[r:REQUIRES_SKILL]->(ol:DreyfusLevel)<-[:HAS_LEVEL]-(o:Skill)
                                         RETURN {id: o.id, name: o.name, rank: ol.rank, strength: r.strength} AS n ORDER BY r.strength DESC },
                       topics: COLLECT { MATCH (l)-[r:REQUIRES_KNOWLEDGE]->(tl:BloomLevel)<-[:HAS_LEVEL]-(t:Topic)
                                         RETURN {id: t.id, name: t.name, rank: tl.rank, strength: r.strength} AS n ORDER BY r.strength DESC },
                       abilities: COLLECT { MATCH (l)-[r:REQUIRES_ABILITY]->(a:Ability)
                                            RETURN {id: a.id, name: a.name, level: r.level, strength: r.strength} AS n ORDER BY r.strength DESC },
                       traits: COLLECT { MATCH (l)-[r:REQUIRES_TRAIT]->(t:PersonalityTrait)
                                         RETURN {name: t.name, level: r.level, strength: r.strength} AS n ORDER BY r.strength DESC }
                   }
               } AS levels
    ").param("id", id)).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| Failure::not_found("skill"))?;
    row.to::<Skill>().map_err(internal)
}

pub async fn get_skill(State(state): State<AppState>, Path(id): Path<String>) -> Answer<Skill> {
    Ok(Json(skill(&state, &id).await?))
}

// ---------------------------------------------------------------------------------------------------------------------
// Topics
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct TopicLevel {
    pub rank: i64, //1 (Remember) to 6 (Create), Bloom's levels
    pub name: String,
    pub description: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Idea {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Option<String>, //concept, claim, norm or value
    pub description: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Topic {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub aliases: Vec<String>,
    pub status: String,
    pub levels: Vec<TopicLevel>,
    pub ideas: Vec<Idea>,
    pub broader: Vec<Found>, //the topics it's a subtopic of
    pub narrower: Vec<Found>, //its subtopics
}

pub async fn topic(state: &AppState, id: &str) -> Result<Topic, Failure> {
    let mut rows = state.graph.execute(query("
        MATCH (t:Topic {id: $id})
        RETURN t.id AS id, t.name AS name, t.description AS description, coalesce(t.aliases, []) AS aliases,
               coalesce(t.status, 'stub') AS status,
               COLLECT { MATCH (t)-[:HAS_LEVEL]->(l:BloomLevel) WITH l ORDER BY l.rank
                         RETURN {rank: l.rank, name: l.name, description: l.description} } AS levels,
               COLLECT { MATCH (t)-[:INCLUDES]->(i:Idea) WITH i ORDER BY i.name
                         RETURN {id: i.id, name: i.name, type: i.type, description: i.description} } AS ideas,
               COLLECT { MATCH (t)-[:SUBTOPIC_OF]->(b:Topic) RETURN {id: b.id, name: b.name, description: b.description} AS b ORDER BY b.name } AS broader,
               COLLECT { MATCH (n:Topic)-[:SUBTOPIC_OF]->(t) RETURN {id: n.id, name: n.name, description: n.description} AS n ORDER BY n.name } AS narrower
    ").param("id", id)).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| Failure::not_found("topic"))?;
    row.to::<Topic>().map_err(internal)
}

pub async fn get_topic(State(state): State<AppState>, Path(id): Path<String>) -> Answer<Topic> {
    Ok(Json(topic(&state, &id).await?))
}

// ---------------------------------------------------------------------------------------------------------------------
// Occupations
// ---------------------------------------------------------------------------------------------------------------------

//something the work takes: a topic or skill to a level (`rank`), an ability to a level (`level`, 0 to 1), or a trait
//the work pulls toward its low end when `opposite`. `importance` is 0 to 1
#[derive(Serialize, Deserialize)]
pub struct Takes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opposite: Option<bool>,
    pub importance: f64,
}

//a physical demand of the work, and how often it has people in it, from 0 (never) to 1 (continually, or every day)
#[derive(Serialize, Deserialize)]
pub struct Demand {
    pub name: String,
    pub group: Option<String>, //position, environment or hazard
    pub frequency: f64,
}

#[derive(Serialize, Deserialize)]
pub struct Occupation {
    pub id: String,
    pub onet_soc: Option<String>, //O*NET's code, for one of its occupations
    pub title: String,
    pub description: Option<String>,
    pub alternate_titles: Vec<String>,
    pub knowledge: Vec<Takes>,
    pub skills: Vec<Takes>,
    pub abilities: Vec<Takes>,
    pub traits: Vec<Takes>,
    pub demands: Vec<Demand>,
}

pub async fn occupation(state: &AppState, id: &str) -> Result<Occupation, Failure> {
    let mut rows = state.graph.execute(query("
        MATCH (o:Occupation {id: $id})
        RETURN o.id AS id, o.onetSoc AS onet_soc, o.title AS title, o.description AS description,
               coalesce(o.alternateTitles, []) AS alternate_titles,
               COLLECT { MATCH (o)-[r:TAKES_KNOWLEDGE]->(b:BloomLevel)<-[:HAS_LEVEL]-(t:Topic)
                         RETURN {id: t.id, name: t.name, rank: b.rank, importance: r.importance} AS k ORDER BY r.importance DESC, t.name } AS knowledge,
               COLLECT { MATCH (o)-[r:TAKES_SKILL]->(l:DreyfusLevel)<-[:HAS_LEVEL]-(s:Skill)
                         RETURN {id: s.id, name: s.name, rank: l.rank, importance: r.importance} AS k ORDER BY r.importance DESC, s.name } AS skills,
               COLLECT { MATCH (o)-[r:TAKES_ABILITY]->(a:Ability)
                         RETURN {id: a.id, name: a.name, level: r.level, importance: r.importance} AS k ORDER BY r.importance DESC, a.name } AS abilities,
               COLLECT { MATCH (o)-[r:TAKES_TRAIT]->(t:PersonalityTrait)
                         RETURN {name: t.name, opposite: coalesce(r.opposite, false), importance: r.importance} AS k ORDER BY r.importance DESC, t.name } AS traits,
               COLLECT { MATCH (o)-[h:HAS_DEMAND]->(d:WorkDemand)
                         RETURN {name: d.name, group: d.group, frequency: h.frequency} AS d ORDER BY h.frequency DESC, d.name } AS demands
    ").param("id", id)).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| Failure::not_found("occupation"))?;
    row.to::<Occupation>().map_err(internal)
}

pub async fn get_occupation(State(state): State<AppState>, Path(id): Path<String>) -> Answer<Occupation> {
    Ok(Json(occupation(&state, &id).await?))
}

// ---------------------------------------------------------------------------------------------------------------------
// Abilities
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct Ability {
    pub id: String,
    pub name: String,
    pub category: Option<String>, //Cognitive, Physical, Psychomotor or Sensory
    pub group: Option<String>,
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub examples: Option<Vec<String>>, //things people do at rising levels of it, in a single ability's answer
}

pub async fn abilities(state: &AppState, id: Option<&str>) -> Result<Vec<Ability>, Failure> {
    let mut rows = state.graph.execute(query("
        MATCH (a:Ability) WHERE $id IS NULL OR a.id = $id
        RETURN a.id AS id, a.name AS name, a.category AS category, a.group AS group, a.description AS description,
               CASE WHEN $id IS NULL THEN null ELSE a.examples END AS examples
        ORDER BY a.category, a.group, a.name
    ").param("id", id)).await.map_err(internal)?;
    let mut abilities = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        abilities.push(row.to::<Ability>().map_err(internal)?);
    }
    Ok(abilities)
}

pub async fn list_abilities(State(state): State<AppState>) -> Answer<Vec<Ability>> {
    Ok(Json(abilities(&state, None).await?))
}

pub async fn get_ability(State(state): State<AppState>, Path(id): Path<String>) -> Answer<Ability> {
    let ability = abilities(&state, Some(&id)).await?.into_iter().next().ok_or_else(|| Failure::not_found("ability"))?;
    Ok(Json(ability))
}

// ---------------------------------------------------------------------------------------------------------------------
// Organizations
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct Organization {
    pub id: String,
    pub name: String,
}

//organizations whose name has what was typed in it. Only ones with a verified account, or with enough people who've
//worked there to have statistics, are listed, so the list says nothing about anyone's small employer
pub async fn organizations(state: &AppState, typed: &str) -> Result<Vec<Organization>, Failure> {
    let Some(key) = atlas_shared::social::organization_key(typed) else {
        return Err(Failure::new(StatusCode::BAD_REQUEST, "Add an organization's name to search for, as ?q=..."));
    };
    let mut rows = state.graph.execute(query(&format!("
        MATCH (o:Organization) WHERE o.key CONTAINS $key
          AND (o.status = 'verified' OR COUNT {{ MATCH (p:Person)-[:WORKED_AT]->(o) WHERE {counted} RETURN DISTINCT p }} >= $min)
        RETURN o.id AS id, o.name AS name
        ORDER BY size(o.key), o.name
        LIMIT $limit
    ", counted = stats::COUNTED))
        .param("key", key)
        .param("min", stats::min_group())
        .param("limit", RESULTS as i64)
    ).await.map_err(internal)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        found.push(row.to::<Organization>().map_err(internal)?);
    }
    Ok(found)
}

pub async fn search_organizations(State(state): State<AppState>, Query(q): Query<Search>) -> Answer<Vec<Organization>> {
    Ok(Json(organizations(&state, &q.q).await?))
}
