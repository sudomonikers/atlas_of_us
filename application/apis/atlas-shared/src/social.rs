//the people in a person's life and how they know them: atlas-jobs' social_import job reads an export of their contacts
//for these, and the api shows them to the person to change and confirm. See documentation/architecture/social.md
use serde::{Deserialize, Serialize};

//the ways people know each other, each its own relationship. Each goes both ways, so which end a link starts at
//doesn't matter
pub const KINDS: [(&str, &str); 5] = [
    ("partner", "PARTNER_OF"),
    ("family", "FAMILY_OF"),
    ("friend", "FRIEND_OF"),
    ("acquaintance", "ACQUAINTANCE_OF"),
    ("colleague", "COLLEAGUE_OF"),
];

//the relationship a kind is kept as
pub fn relationship(kind: &str) -> Option<&'static str> {
    KINDS.iter().find(|(k, _)| *k == kind).map(|(_, rel)| *rel)
}

//every kind's relationship, for a pattern that matches any of them: PARTNER_OF|FAMILY_OF|...
pub fn relationships() -> String {
    KINDS.map(|(_, rel)| rel).join("|")
}

//how they might know someone, from what the export says about them
#[derive(Serialize, Deserialize, Clone)]
pub struct Suggestion {
    pub kind: String, //one of KINDS
    pub why: String, //in a few words
}

//someone in the export, as one card. Emails are lowercased and phones in +E.164 where they can be
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Candidate {
    pub name: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
    pub linkedin: Option<String>, //their profile's url
    pub organization: Option<String>,
    pub title: Option<String>,
    pub hints: Vec<String>, //what the export says about how they're related, such as "mother" or "Mom"
    pub connected_on: Option<String>, //when they connected on LinkedIn, yyyy-mm-dd
    pub suggestion: Option<Suggestion>,
    pub existing: Option<String>, //the id of the person already in their people this is, by an email, phone or profile
    #[serde(default)]
    pub full_name: bool, //whether the export gave their name as a given and a family name
    #[serde(default)]
    pub check_name: bool, //whether their name may not be their full name, such as "Mom" or an emoji, for them to check
}

//a job the person who exported it had, from LinkedIn's Positions.csv
#[derive(Serialize, Deserialize, Clone)]
pub struct Position {
    pub organization: String,
    pub title: Option<String>,
    pub from: Option<String>, //yyyy-mm, or yyyy
    pub to: Option<String>, //missing while it's their job now
}

//everything an export has, as it's kept on the Person until they confirm it
#[derive(Serialize, Deserialize, Clone)]
pub struct Imported {
    pub source: String, //linkedin, vcard or google
    pub contacts: Vec<Candidate>,
    pub positions: Vec<Position>,
}

pub fn email_key(email: &str) -> Option<String> {
    let email = email.trim().to_lowercase();
    (email.contains('@') && !email.contains(char::is_whitespace)).then(|| format!("email:{email}"))
}

//a phone in +E.164. One without a country code is taken to be North American when it has the digits for it, and
//otherwise can't be matched on
pub fn normalize_phone(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    let international = if raw.starts_with('+') {
        digits
    } else if let Some(d) = digits.strip_prefix("00") {
        d.to_string()
    } else if digits.len() == 10 {
        format!("1{digits}")
    } else if digits.len() == 11 && digits.starts_with('1') {
        digits
    } else {
        return None;
    };
    ((8..=15).contains(&international.len()) && !international.starts_with('0')).then(|| format!("+{international}"))
}

pub fn phone_key(phone: &str) -> Option<String> {
    normalize_phone(phone).map(|p| format!("phone:{p}"))
}

//a LinkedIn profile's url as https://www.linkedin.com/in/<name>, however it was written
pub fn linkedin_url(url: &str) -> Option<String> {
    let lower = url.trim().to_lowercase();
    let (_, rest) = lower.split_once("linkedin.com/in/")?;
    let name = rest.split(['/', '?', '#']).next()?;
    (!name.is_empty()).then(|| format!("https://www.linkedin.com/in/{name}"))
}

pub fn linkedin_key(url: &str) -> Option<String> {
    linkedin_url(url).map(|u| format!("linkedin:{u}"))
}

//every way someone can be matched on, as `email:<lowercased>`, `phone:<+E.164>` or `linkedin:<its url>`
pub fn keys(emails: &[String], phones: &[String], linkedin: Option<&str>) -> Vec<String> {
    let mut keys: Vec<String> = emails.iter().filter_map(|e| email_key(e))
        .chain(phones.iter().filter_map(|p| phone_key(p)))
        .chain(linkedin.and_then(linkedin_key))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

//an organization by its name without case, punctuation or a legal ending, so "Acme, Inc." is "Acme Inc" is "acme"
pub fn organization_key(name: &str) -> Option<String> {
    const ENDINGS: [&str; 12] = ["inc", "llc", "ltd", "limited", "corp", "corporation", "co", "company", "gmbh", "plc", "sa", "ag"];
    let lower = name.to_lowercase();
    let mut words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    while words.len() > 1 && words.last().is_some_and(|w| ENDINGS.contains(w)) {
        words.pop();
    }
    (!words.is_empty()).then(|| words.join(" "))
}

//the id of the Organization a name resolves to by its key, made when there's none, as whoever records it names it. None
//for a name with no key. Every crate that names an organization finds it here, so each exists once
pub async fn resolve_organization(graph: &crate::graph::Graph, name: &str) -> Result<Option<String>, neo4rs::Error> {
    let Some(key) = organization_key(name) else { return Ok(None) };
    let mut rows = graph.execute(neo4rs::query("
        MERGE (o:Organization {key: $key})
          ON CREATE SET o:Atlas, o.id = randomUUID(), o.name = $name, o.createdAt = datetime()
        RETURN o.id AS id
    ").param("key", key).param("name", name.trim())).await?;
    match rows.next().await? {
        Some(row) => Ok(Some(row.get("id")?)),
        None => Ok(None),
    }
}

//whether a character belongs in a name: a letter in any script, an accent written as its own character, a space, or a
//hyphen, apostrophe, period or comma
fn in_name(c: char) -> bool {
    c.is_alphabetic() || c.is_whitespace() || "-'\u{2019}.,".contains(c)
        || matches!(c, '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

//whether a name someone's saved under is worth the person checking before it's added: one with anything but letters in
//it, such as an emoji or a number ("Dr. Lulu 🥰 Li", "Mom 2"), or one word the export didn't give as a given and a
//family name ("Mom", "Jane")
pub fn check_name(name: &str, full: bool) -> bool {
    let words = name.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).count();
    !name.chars().all(in_name) || (!full && words < 2)
}
