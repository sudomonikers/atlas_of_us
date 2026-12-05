//The personality model: the Big Five domains, the 30 traits we measure, how traits interact, the ICF functions that
//correspond to them, and the skills that take each
use axum::{Json, Router, extract::{Path, Query, State}, http::StatusCode, routing::get};
use neo4rs::query;
use serde::{Deserialize, Serialize};

use crate::state::AppState;

use super::internal;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/traits", get(list_all_personality_traits))
        .route("/traits/{id}/skills", get(list_trait_skills))
        .route("/domains", get(list_domains))
}


#[derive(Serialize, Deserialize)]
pub struct PersonalityTrait {
    name: String,
    description: Option<String>,
    id: String,
    domain: String, //the PersonalityDomain's key, e.g. 'openness'
    average: Option<f64>, //everyone's mean value for the trait, 0 to 1. Missing until someone has been measured on it
}

pub async fn list_all_personality_traits(State(state): State<AppState>) -> Result<Json<Vec<PersonalityTrait>>, (StatusCode, String)> {
    let mut rows = state.graph.execute(query("
            MATCH (d:PersonalityDomain)-[:HAS_FACET]->(p:PersonalityTrait)
            OPTIONAL MATCH (:Person)-[r:HAS_PERSONALITY_TRAIT]->(p)
            RETURN p.name AS name, p.description AS description, p.id AS id, d.key AS domain,
                   avg(toFloat(r.value)) AS average
            ORDER BY name"
        )).await.map_err(internal)?;

    let mut traits = Vec::new();
    while let Some(row) = rows.next().await.map_err(internal)? {
        traits.push(row.to::<PersonalityTrait>().map_err(internal)?);
    }
    Ok(Json(traits))
}

//a skill whose levels take a trait, with how much the strongest of them matters, 0 to 1
#[derive(Serialize, Deserialize)]
pub struct TraitSkill {
    id: String,
    name: String,
    status: String,
    strength: f64,
}

#[derive(Serialize, Deserialize)]
pub struct TraitCenter {
    id: String,
    name: String,
    description: Option<String>, //its overview, or its one-line description where it has none
    domain: Option<String>, //the PersonalityDomain's key, e.g. 'openness'
}

//a trait and a page of the skills that take it, strongest first, with how many take it in all
#[derive(Serialize)]
pub struct TraitSkills {
    #[serde(rename = "trait")]
    r#trait: TraitCenter,
    skills: Vec<TraitSkill>,
    total: i64,
}

#[derive(Deserialize)]
pub struct SkillsPage {
    #[serde(default)]
    skip: i64,
}

//how many skills come at a time, the same as a page of a skill's neighbors
const SKILLS_PAGE: i64 = 12;

//the skills whose levels take a trait, a page at a time from `skip`, for exploring from the trait on the skills graph
pub async fn list_trait_skills(State(state): State<AppState>, Path(id): Path<String>, Query(page): Query<SkillsPage>) -> Result<Json<TraitSkills>, (StatusCode, String)> {
    let mut rows = state.graph.execute(query("
        MATCH (t:PersonalityTrait {id: $id})
        RETURN {id: t.id, name: t.name, description: coalesce(t.overview, t.description),
                domain: COLLECT { MATCH (d:PersonalityDomain)-[:HAS_FACET]->(t) RETURN d.key }[0]} AS trait,
               COLLECT {
                   MATCH (s:Skill)-[:HAS_LEVEL]->(:DreyfusLevel)-[r:REQUIRES_TRAIT]->(t)
                   WITH s, max(r.strength) AS strength ORDER BY strength DESC, s.name
                   SKIP $skip LIMIT $limit
                   RETURN {id: s.id, name: s.name, status: s.status, strength: strength}
               } AS skills,
               COUNT { MATCH (s:Skill)-[:HAS_LEVEL]->(:DreyfusLevel)-[:REQUIRES_TRAIT]->(t) WITH DISTINCT s RETURN s } AS total
    ").param("id", id).param("skip", page.skip.max(0)).param("limit", SKILLS_PAGE)).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "There's no such personality trait.".to_string()))?;
    Ok(Json(TraitSkills {
        r#trait: row.get("trait").map_err(internal)?,
        skills: row.get("skills").map_err(internal)?,
        total: row.get("total").map_err(internal)?,
    }))
}

#[derive(Serialize, Deserialize)]
pub struct Interaction {
    name: String, //the other trait
    description: String,
}

//a temperament and personality function of the WHO's ICF that corresponds to a domain or trait, and whether it's the
//domain or trait's opposite end
#[derive(Serialize, Deserialize)]
pub struct Icf {
    code: String, //such as b1260
    name: String,
    opposite: bool,
}

#[derive(Serialize, Deserialize)]
pub struct DomainTrait {
    id: String,
    name: String,
    description: Option<String>,
    overview: Option<String>,
    high_good: Vec<String>, //where being high helps
    low_good: Vec<String>, //where being low helps
    high_watch: Vec<String>, //what to watch out for when high
    low_watch: Vec<String>, //what to watch out for when low
    interactions: Vec<Interaction>,
    icf: Vec<Icf>,
}

#[derive(Serialize, Deserialize)]
pub struct Domain {
    key: String,
    name: String,
    overview: Option<String>,
    high_good: Vec<String>, //where being high helps
    low_good: Vec<String>, //where being low helps
    high_watch: Vec<String>, //what to watch out for when high
    low_watch: Vec<String>, //what to watch out for when low
    traits: Vec<DomainTrait>,
    icf: Vec<Icf>,
}

//every domain with its traits, each with what being high or low on it means and how it interacts with other traits,
//and the ICF functions that correspond to it
pub async fn list_domains(State(state): State<AppState>) -> Result<Json<Vec<Domain>>, (StatusCode, String)> {
    //built inside out: each trait's interactions, then each domain's traits, then the domains
    let mut rows = state.graph.execute(query("
        MATCH (d:PersonalityDomain)
        OPTIONAL MATCH (d)-[:HAS_FACET]->(t:PersonalityTrait)
        OPTIONAL MATCH (t)-[r:INTERACTS_WITH]->(o:PersonalityTrait)
        WITH d, t, r, o ORDER BY o.name
        WITH d, t, collect(CASE WHEN o IS NULL THEN null ELSE {name: o.name, description: r.description} END) AS interactions
        ORDER BY t.name
        WITH d, collect(CASE WHEN t IS NULL THEN null ELSE {
            id: t.id, name: t.name, description: t.description, overview: t.overview,
            high_good: t.highGood, low_good: t.lowGood, high_watch: t.highWatch, low_watch: t.lowWatch,
            interactions: interactions,
            icf: COLLECT { MATCH (f:BodyFunction)-[c:CORRESPONDS_TO]->(t) RETURN {code: f.code, name: f.name, opposite: c.opposite} ORDER BY f.code }
        } END) AS traits
        ORDER BY d.order
        WITH collect({
            key: d.key, name: d.name, overview: d.overview,
            high_good: d.highGood, low_good: d.lowGood, high_watch: d.highWatch, low_watch: d.lowWatch,
            traits: traits,
            icf: COLLECT { MATCH (f:BodyFunction)-[c:CORRESPONDS_TO]->(d) RETURN {code: f.code, name: f.name, opposite: c.opposite} ORDER BY f.code }
        }) AS domains
        RETURN domains
    ")).await.map_err(internal)?;

    let row = rows.next().await.map_err(internal)?.ok_or_else(|| internal("no domains row"))?;
    Ok(Json(row.get::<Vec<Domain>>("domains").map_err(internal)?))
}

