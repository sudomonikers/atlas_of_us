//the people in a person's life and how they know them: friends, family and the people they work with, and where each
//has worked. Everyone is a Person, one node however many people know them. Someone without an account is a stub that
//holds what was imported about them, with their emails, phones and LinkedIn profile on its PersonConfig, until they
//make an account with one of those and set it themselves. A person's people are seen by anyone when their profile is
//public. See documentation/architecture/social.md
use std::collections::HashMap;

use atlas_shared::social::{self, TYPES};
use axum::{Json, Router, extract::{Path, State}, http::StatusCode, routing::{delete, get, patch, post}};
use neo4rs::{Graph, query};
use serde::{Deserialize, Serialize};

use crate::{auth::AuthUser, state::AppState};

pub mod import;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(get_network))
        .route("/u/{username}", get(get_people_of))
        .route("/people", post(add_person))
        .route("/people/{id}", patch(edit_person).delete(remove_person))
        .route("/relationships", post(set_relationship))
        .route("/relationships/{id}", delete(remove_relationship))
        .route("/jobs", post(set_job))
        .route("/jobs/{id}", delete(remove_job))
        .nest("/import", import::router())
}

const MAX_NAME_CHARS: usize = 200;
const MAX_NOTE_CHARS: usize = 2000;
const MAX_HANDLES: usize = 10; //emails, and phones, on one card
//how many rows go to the graph in one write
const CHUNK: usize = 1000;

type Failure = (StatusCode, String);

fn internal(e: impl std::fmt::Display) -> Failure {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn bad_request(message: &str) -> Failure {
    (StatusCode::BAD_REQUEST, message.to_string())
}

//someone in their people. An account's name is its own and its emails and phones stay its own, and a stub has what
//was imported or added about them
#[derive(Serialize, Deserialize)]
struct Contact {
    id: String,
    name: String,
    emails: Vec<String>,
    phones: Vec<String>,
    linkedin: Option<String>,
    note: Option<String>, //theirs, about this person
    source: Option<String>, //manual, linkedin, vcard or google
    account: bool, //whether they've made an account, and set their own name
    username: Option<String>, //their Atlas profile, when they have a public one
}

//a link they drew between two of their people, or them and one
#[derive(Serialize, Deserialize)]
struct Relationship {
    id: String,
    from: String,
    to: String,
    #[serde(rename = "type")]
    kind_of: String, //friend, family or work
    kind: String, //what `to` is to `from`
    closeness: Option<i64>, //1 to 5
    since: Option<String>, //yyyy, yyyy-mm or yyyy-mm-dd
    note: Option<String>,
}

//somewhere one of their people, or they, worked, as they say
#[derive(Serialize, Deserialize)]
struct Job {
    id: String,
    person: String,
    organization: String,
    title: Option<String>,
    from: Option<String>,
    to: Option<String>, //missing while it's their job now
}

#[derive(Serialize)]
pub struct Network {
    me: String, //the id of whose people they are, the middle of the graph
    name: String,
    people: Vec<Contact>,
    relationships: Vec<Relationship>,
    jobs: Vec<Job>,
}

async fn network(graph: &Graph, me: &str) -> Result<Network, Failure> {
    //each kind of link is its own relationship, read on its `by` index
    let relationships = TYPES.iter().map(|(kind_of, rel, _)| format!("
        COLLECT {{ MATCH (a:Person)-[r:{rel} {{by: $me}}]->(b:Person)
                   RETURN {{id: r.id, from: a.id, to: b.id, type: '{kind_of}', kind: r.kind, closeness: r.closeness, since: r.since, note: r.note}} }}
    ")).collect::<Vec<_>>().join(" + ");
    let mut rows = graph.execute(query(&format!("
        MATCH (me:Person {{id: $me}})
        RETURN me.id AS me, trim(coalesce(me.firstName, '') + ' ' + coalesce(me.lastName, '')) AS name,
               COLLECT {{ MATCH (me)-[k:HAS_CONTACT]->(c:Person)
                          OPTIONAL MATCH (c)-[:HAS_CONFIG]->(cc:PersonConfig)
                          WITH k, c, cc, c.username IS NOT NULL AS account
                          RETURN {{id: c.id,
                                  name: CASE WHEN account THEN trim(coalesce(c.firstName, '') + ' ' + coalesce(c.lastName, '')) ELSE c.name END,
                                  emails: CASE WHEN account THEN [] ELSE coalesce(cc.emails, []) END,
                                  phones: CASE WHEN account THEN [] ELSE coalesce(cc.phones, []) END,
                                  linkedin: CASE WHEN account THEN null ELSE cc.linkedin END,
                                  note: k.note, source: k.source, account: account,
                                  username: CASE WHEN c.public THEN c.username END}} AS c ORDER BY toLower(c.name) }} AS people,
               {relationships} AS relationships,
               COLLECT {{ MATCH (a:Person)-[w:WORKED_AT {{by: $me}}]->(o:Organization)
                          RETURN {{id: w.id, person: a.id, organization: o.name, title: w.title, from: w.from, to: w.to}} }} AS jobs
    ")).param("me", me)).await.map_err(internal)?;
    let row = rows.next().await.map_err(internal)?.ok_or_else(|| (StatusCode::NOT_FOUND, "That person doesn't exist.".to_string()))?;
    Ok(Network {
        me: row.get("me").map_err(internal)?,
        name: row.get("name").map_err(internal)?,
        people: row.get("people").map_err(internal)?,
        relationships: row.get("relationships").map_err(internal)?,
        jobs: row.get("jobs").map_err(internal)?,
    })
}

async fn get_network(State(state): State<AppState>, user: AuthUser) -> Result<Json<Network>, Failure> {
    Ok(Json(network(&state.graph, &user.person_id).await?))
}

//someone else's people, seen the way their profile is: by anyone when it's public, and only by them when it's private
async fn get_people_of(State(state): State<AppState>, user: AuthUser, Path(username): Path<String>) -> Result<Json<Network>, Failure> {
    let mut rows = state.graph.execute(query("
        MATCH (p:Person {username: toLower($username)})
        WHERE coalesce(p.public, false) OR p.id = $viewerId
        RETURN p.id AS id
    ").param("username", username).param("viewerId", user.person_id.as_str())).await.map_err(internal)?;
    let id: String = rows.next().await.map_err(internal)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Their people aren't public.".to_string()))?
        .get("id").map_err(internal)?;
    drop(rows);
    Ok(Json(network(&state.graph, &id).await?))
}

//someone to add to their people, or what to change about one
#[derive(Deserialize, Clone, Default)]
pub struct Card {
    pub name: String,
    #[serde(default)]
    pub emails: Vec<String>,
    #[serde(default)]
    pub phones: Vec<String>,
    pub linkedin: Option<String>,
    pub note: Option<String>,
}

impl Card {
    //trimmed, with emails lowercased and phones in +E.164 where they can be, or why it can't be added
    fn checked(mut self) -> Result<Card, Failure> {
        self.name = self.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.name.is_empty() || self.name.chars().count() > MAX_NAME_CHARS {
            return Err(bad_request(&format!("Give them a name of {MAX_NAME_CHARS} characters or fewer.")));
        }
        self.emails = self.emails.iter().map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()).collect();
        if self.emails.iter().any(|e| social::email_key(e).is_none()) {
            return Err(bad_request("One of those doesn't look like an email address."));
        }
        self.phones = self.phones.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).map(|p| social::normalize_phone(p).unwrap_or_else(|| p.to_string())).collect();
        if self.emails.len() > MAX_HANDLES || self.phones.len() > MAX_HANDLES {
            return Err(bad_request(&format!("A card can have up to {MAX_HANDLES} emails and {MAX_HANDLES} phones.")));
        }
        self.linkedin = match self.linkedin.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
            Some(l) => Some(social::linkedin_url(l).ok_or_else(|| bad_request("A LinkedIn profile's link has linkedin.com/in/ in it."))?),
            None => None,
        };
        self.note = self.note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        if self.note.as_deref().is_some_and(|n| n.chars().count() > MAX_NOTE_CHARS) {
            return Err(bad_request(&format!("Keep the note to {MAX_NOTE_CHARS} characters.")));
        }
        Ok(self)
    }

    fn keys(&self) -> Vec<String> {
        social::keys(&self.emails, &self.phones, self.linkedin.as_deref())
    }
}

//who each of the keys reaches, by `social::keys`: an account by its own email or phone, and a stub by the emails, phones
//and profile on its PersonConfig. An account comes first where a key reaches both
pub async fn reached(graph: &Graph, keys: &[String]) -> Result<HashMap<String, String>, neo4rs::Error> {
    let mut rows = graph.execute(query("
        WITH $keys AS keys
        RETURN COLLECT { UNWIND keys AS k WITH k WHERE k STARTS WITH 'email:' MATCH (p:Person {email: substring(k, 6)}) RETURN [k, p.id] }
             + COLLECT { UNWIND keys AS k WITH k WHERE k STARTS WITH 'phone:' MATCH (p:Person {phone: substring(k, 6)}) RETURN [k, p.id] }
             + COLLECT { MATCH (p:Person)-[:HAS_CONFIG]->(c:PersonConfig) WHERE p.username IS NULL
                         UNWIND [e IN coalesce(c.emails, []) | 'email:' + e] + [x IN coalesce(c.phones, []) | 'phone:' + x]
                                + [l IN CASE WHEN c.linkedin IS NULL THEN [] ELSE [c.linkedin] END | 'linkedin:' + l] AS k
                         WITH p, k WHERE k IN keys
                         RETURN [k, p.id] } AS reached
    ").param("keys", keys.to_vec())).await?;
    let pairs: Vec<Vec<String>> = match rows.next().await? {
        Some(row) => row.get("reached")?,
        None => Vec::new(),
    };
    let mut reaches = HashMap::new();
    for pair in pairs {
        if let [k, id] = &pair[..] {
            reaches.entry(k.clone()).or_insert_with(|| id.clone());
        }
    }
    Ok(reaches)
}

//adds each card to their people and gives back the id of the person it is: `existing` when that's one of their people
//already, otherwise whoever an email, phone or profile on it reaches, or a new stub. A card that reaches them is left
//out, with None. A stub takes the card's name, as the person confirmed it, and what the card adds to how they're
//reached. An account keeps what it set
pub async fn add_people(graph: &Graph, me: &str, cards: &[(Card, Option<String>)], source: &str) -> Result<Vec<Option<String>>, neo4rs::Error> {
    let keys: Vec<Vec<String>> = cards.iter().map(|(c, _)| c.keys()).collect();
    let mut reaches = reached(graph, &keys.concat()).await?;
    let mut rows = graph.execute(query("
        MATCH (me:Person {id: $me})
        RETURN COLLECT { MATCH (me)-[:HAS_CONTACT]->(c:Person) WHERE c.id IN $existing RETURN c.id } AS mine
    ").param("me", me).param("existing", cards.iter().filter_map(|(_, e)| e.clone()).collect::<Vec<_>>())).await?;
    let mine: Vec<String> = match rows.next().await? {
        Some(row) => row.get("mine")?,
        None => return Ok(vec![None; cards.len()]),
    };
    drop(rows);

    let mut ids = Vec::with_capacity(cards.len());
    let mut writes = Vec::new();
    for ((card, existing), keys) in cards.iter().zip(keys) {
        let id = existing.clone().filter(|e| mine.contains(e))
            .or_else(|| keys.iter().find_map(|k| reaches.get(k).cloned()))
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        if id == me {
            ids.push(None);
            continue;
        }
        //an email, phone or profile reaches one person, so one that reaches someone else stays theirs, and two cards in
        //one batch that share one are one person
        let free = |key: Option<String>| key.is_none_or(|k| reaches.get(&k).is_none_or(|r| *r == id));
        let emails: Vec<String> = card.emails.iter().filter(|e| free(social::email_key(e))).cloned().collect();
        let phones: Vec<String> = card.phones.iter().filter(|p| free(social::phone_key(p))).cloned().collect();
        let linkedin = card.linkedin.clone().filter(|l| free(social::linkedin_key(l)));
        for k in keys {
            reaches.entry(k).or_insert_with(|| id.clone());
        }
        writes.push(neo4rs::BoltType::from(HashMap::from([
            ("id", neo4rs::BoltType::from(id.as_str())),
            ("name", card.name.as_str().into()),
            ("emails", emails.into()),
            ("phones", phones.into()),
            ("linkedin", linkedin.into()),
            ("note", card.note.clone().into()),
        ])));
        ids.push(Some(id));
    }
    for chunk in writes.chunks(CHUNK) {
        graph.run(query("
            MATCH (me:Person {id: $me})
            UNWIND $rows AS row
            MERGE (p:Person {id: row.id}) ON CREATE SET p.createdAt = datetime()
            SET p.name = CASE WHEN p.username IS NULL THEN row.name ELSE p.name END
            MERGE (me)-[k:HAS_CONTACT]->(p) ON CREATE SET k.addedAt = datetime(), k.source = $source
            SET k.note = coalesce(row.note, k.note), k.updatedAt = datetime()
            WITH p, row WHERE p.username IS NULL
            MERGE (p)-[:HAS_CONFIG]->(c:PersonConfig)
            SET c.emails = coalesce(c.emails, []) + [e IN row.emails WHERE NOT e IN coalesce(c.emails, [])],
                c.phones = coalesce(c.phones, []) + [x IN row.phones WHERE NOT x IN coalesce(c.phones, [])],
                c.linkedin = coalesce(c.linkedin, row.linkedin)
        ").param("me", me).param("rows", chunk.to_vec()).param("source", source)).await?;
    }
    Ok(ids)
}

//their people, with the id of who was just added
#[derive(Serialize)]
struct Added {
    id: String,
    #[serde(flatten)]
    network: Network,
}

async fn add_person(State(state): State<AppState>, user: AuthUser, Json(card): Json<Card>) -> Result<Json<Added>, Failure> {
    let card = card.checked()?;
    let added = add_people(&state.graph, &user.person_id, &[(card, None)], "manual").await.map_err(internal)?;
    let Some(Some(id)) = added.into_iter().next() else {
        return Err(bad_request("That's you. Add the people in your life."));
    };
    Ok(Json(Added { id, network: network(&state.graph, &user.person_id).await? }))
}

//changes one of their people. Their note is theirs to change. A stub's name, emails, phones and profile are changed
//for everyone who has them, and an account's are its own, so only the note changes for one
async fn edit_person(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>, Json(card): Json<Card>) -> Result<Json<Network>, Failure> {
    let card = card.checked()?;
    let mut rows = state.graph.execute(query("
        MATCH (:Person {id: $me})-[:HAS_CONTACT]->(p:Person {id: $id})
        RETURN p.username IS NOT NULL AS account
    ").param("me", user.person_id.as_str()).param("id", id.as_str())).await.map_err(internal)?;
    let account: bool = rows.next().await.map_err(internal)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "They aren't in your people.".to_string()))?
        .get("account").map_err(internal)?;
    drop(rows);
    if !account && reached(&state.graph, &card.keys()).await.map_err(internal)?.values().any(|r| *r != id) {
        return Err((StatusCode::CONFLICT, "Someone else is already reached at one of those.".to_string()));
    }
    state.graph.run(query("
        MATCH (:Person {id: $me})-[k:HAS_CONTACT]->(p:Person {id: $id})
        SET k.note = $note, k.updatedAt = datetime()
        WITH p WHERE p.username IS NULL
        SET p.name = $name
        MERGE (p)-[:HAS_CONFIG]->(c:PersonConfig)
        SET c.emails = $emails, c.phones = $phones, c.linkedin = $linkedin
    ").param("me", user.person_id.as_str()).param("id", id.as_str()).param("name", card.name.as_str())
        .param("emails", card.emails.clone()).param("phones", card.phones.clone()).param("linkedin", card.linkedin.clone())
        .param("note", card.note.clone())).await.map_err(internal)?;
    Ok(Json(network(&state.graph, &user.person_id).await?))
}

//takes them out of their people, with every link they drew to them
async fn remove_person(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Network>, Failure> {
    let mut rows = state.graph.execute(query("
        MATCH (:Person {id: $me})-[k:HAS_CONTACT]->(p:Person {id: $id})
        DELETE k
        WITH p
        CALL {
            WITH p
            MATCH (p)-[r:FRIEND_OF|FAMILY_OF|WORKS_WITH|WORKED_AT]-() WHERE r.by = $me
            DELETE r
        }
        RETURN p.id AS id
    ").param("me", user.person_id.as_str()).param("id", id.as_str())).await.map_err(internal)?;
    if rows.next().await.map_err(internal)?.is_none() {
        return Err((StatusCode::NOT_FOUND, "They aren't in your people.".to_string()));
    }
    drop(rows);
    Ok(Json(network(&state.graph, &user.person_id).await?))
}

//whether every id is them or one of their people
async fn in_network(graph: &Graph, me: &str, ids: &[&str]) -> Result<bool, Failure> {
    let mut rows = graph.execute(query("
        MATCH (me:Person {id: $me})
        RETURN all(id IN $ids WHERE id = $me OR EXISTS { (me)-[:HAS_CONTACT]->(:Person {id: id}) }) AS ok
    ").param("me", me).param("ids", ids.iter().map(|s| s.to_string()).collect::<Vec<_>>())).await.map_err(internal)?;
    Ok(rows.next().await.map_err(internal)?.and_then(|r| r.get::<bool>("ok").ok()).unwrap_or(false))
}

//yyyy, yyyy-mm or yyyy-mm-dd
fn date_ok(date: &str) -> bool {
    let parts: Vec<&str> = date.split('-').collect();
    !parts.is_empty() && parts.len() <= 3 && parts[0].len() == 4 && parts[1..].iter().all(|p| p.len() == 2)
        && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
}

//a link to draw, from them or one of their people to another
#[derive(Deserialize, Clone)]
pub struct Link {
    pub from: String,
    pub to: String,
    #[serde(rename = "type")]
    pub kind_of: String,
    pub kind: String,
    pub closeness: Option<i64>,
    pub since: Option<String>,
    pub note: Option<String>,
}

impl Link {
    fn checked(mut self) -> Result<(Link, &'static str), Failure> {
        let rel = social::relationship(&self.kind_of, &self.kind).ok_or_else(|| bad_request("Pick how they know each other."))?;
        if self.from == self.to {
            return Err(bad_request("Pick two different people."));
        }
        if self.closeness.is_some_and(|c| !(1..=5).contains(&c)) {
            return Err(bad_request("Closeness goes from 1 to 5."));
        }
        self.since = self.since.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if self.since.as_deref().is_some_and(|s| !date_ok(s)) {
            return Err(bad_request("Give when as a year, a month or a day."));
        }
        self.note = self.note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        if self.note.as_deref().is_some_and(|n| n.chars().count() > MAX_NOTE_CHARS) {
            return Err(bad_request(&format!("Keep the note to {MAX_NOTE_CHARS} characters.")));
        }
        Ok((self, rel))
    }
}

//draws the links, each one a person has drawn of its kind between two people, in place of any they drew before
pub async fn draw(graph: &Graph, me: &str, links: &[(Link, &str)], source: &str) -> Result<(), neo4rs::Error> {
    for (_, rel, _) in TYPES {
        let rows: Vec<neo4rs::BoltType> = links.iter().filter(|(_, r)| *r == rel).map(|(l, _)| neo4rs::BoltType::from(HashMap::from([
            ("from", neo4rs::BoltType::from(l.from.as_str())),
            ("to", l.to.as_str().into()),
            ("kind", l.kind.as_str().into()),
            ("closeness", l.closeness.into()),
            ("since", l.since.clone().into()),
            ("note", l.note.clone().into()),
        ]))).collect();
        for chunk in rows.chunks(CHUNK) {
            graph.run(query(&format!("
                UNWIND $rows AS row
                MATCH (a:Person {{id: row.from}}), (b:Person {{id: row.to}})
                OPTIONAL MATCH (a)-[old:{rel} {{by: $me}}]-(b)
                WITH a, b, row, collect(old) AS olds, head(collect(old.id)) AS kept
                FOREACH (o IN olds | DELETE o)
                CREATE (a)-[:{rel} {{id: coalesce(kept, randomUUID()), by: $me, kind: row.kind, closeness: row.closeness,
                                    since: row.since, note: row.note, source: $source, updatedAt: datetime()}}]->(b)
            ")).param("me", me).param("rows", chunk.to_vec()).param("source", source)).await?;
        }
    }
    Ok(())
}

async fn set_relationship(State(state): State<AppState>, user: AuthUser, Json(link): Json<Link>) -> Result<Json<Network>, Failure> {
    let (link, rel) = link.checked()?;
    if !in_network(&state.graph, &user.person_id, &[&link.from, &link.to]).await? {
        return Err((StatusCode::NOT_FOUND, "They aren't in your people.".to_string()));
    }
    draw(&state.graph, &user.person_id, &[(link, rel)], "manual").await.map_err(internal)?;
    Ok(Json(network(&state.graph, &user.person_id).await?))
}

async fn remove_relationship(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Network>, Failure> {
    let mut rows = state.graph.execute(query("
        MATCH ()-[r:FRIEND_OF|FAMILY_OF|WORKS_WITH {id: $id}]->() WHERE r.by = $me
        DELETE r
        RETURN count(*) AS removed
    ").param("me", user.person_id.as_str()).param("id", id.as_str())).await.map_err(internal)?;
    if rows.next().await.map_err(internal)?.and_then(|r| r.get::<i64>("removed").ok()).unwrap_or(0) == 0 {
        return Err((StatusCode::NOT_FOUND, "That link isn't one of yours.".to_string()));
    }
    drop(rows);
    Ok(Json(network(&state.graph, &user.person_id).await?))
}

//where someone worked, as they say
#[derive(Deserialize, Clone)]
pub struct Work {
    pub person: String,
    pub organization: String,
    pub title: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

//records where each worked, one job per person and organization, the organizations made as they're first named
pub async fn record_work(graph: &Graph, me: &str, work: &[Work], source: &str) -> Result<(), neo4rs::Error> {
    let rows: Vec<neo4rs::BoltType> = work.iter().filter_map(|w| Some(neo4rs::BoltType::from(HashMap::from([
        ("person", neo4rs::BoltType::from(w.person.as_str())),
        ("key", social::organization_key(&w.organization)?.into()),
        ("name", w.organization.trim().into()),
        ("title", w.title.clone().into()),
        ("from", w.from.clone().into()),
        ("to", w.to.clone().into()),
    ])))).collect();
    for chunk in rows.chunks(CHUNK) {
        graph.run(query("
            UNWIND $rows AS row
            MATCH (p:Person {id: row.person})
            MERGE (o:Organization {key: row.key}) ON CREATE SET o.id = randomUUID(), o.name = row.name, o.createdAt = datetime()
            MERGE (p)-[w:WORKED_AT {by: $me}]->(o) ON CREATE SET w.id = randomUUID(), w.source = $source, w.createdAt = datetime()
            SET w.title = coalesce(row.title, w.title), w.from = coalesce(row.from, w.from), w.to = row.to, w.updatedAt = datetime()
        ").param("me", me).param("rows", chunk.to_vec()).param("source", source)).await?;
    }
    Ok(())
}

async fn set_job(State(state): State<AppState>, user: AuthUser, Json(mut work): Json<Work>) -> Result<Json<Network>, Failure> {
    work.organization = work.organization.trim().to_string();
    if social::organization_key(&work.organization).is_none() || work.organization.chars().count() > MAX_NAME_CHARS {
        return Err(bad_request(&format!("Name the organization, in {MAX_NAME_CHARS} characters or fewer.")));
    }
    let tidy = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    (work.title, work.from, work.to) = (tidy(work.title), tidy(work.from), tidy(work.to));
    if work.title.as_deref().is_some_and(|t| t.chars().count() > MAX_NAME_CHARS) {
        return Err(bad_request(&format!("Keep the title to {MAX_NAME_CHARS} characters.")));
    }
    if [&work.from, &work.to].into_iter().flatten().any(|d| !date_ok(d)) {
        return Err(bad_request("Give when as a year, a month or a day."));
    }
    if !in_network(&state.graph, &user.person_id, &[&work.person]).await? {
        return Err((StatusCode::NOT_FOUND, "They aren't in your people.".to_string()));
    }
    record_work(&state.graph, &user.person_id, &[work], "manual").await.map_err(internal)?;
    Ok(Json(network(&state.graph, &user.person_id).await?))
}

//takes away a job they recorded
async fn remove_job(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Result<Json<Network>, Failure> {
    let mut rows = state.graph.execute(query("
        MATCH ()-[w:WORKED_AT {id: $id}]->(:Organization) WHERE w.by = $me
        DELETE w
        RETURN count(*) AS removed
    ").param("me", user.person_id.as_str()).param("id", id.as_str())).await.map_err(internal)?;
    if rows.next().await.map_err(internal)?.and_then(|r| r.get::<i64>("removed").ok()).unwrap_or(0) == 0 {
        return Err((StatusCode::NOT_FOUND, "That job isn't one you recorded.".to_string()));
    }
    drop(rows);
    Ok(Json(network(&state.graph, &user.person_id).await?))
}
