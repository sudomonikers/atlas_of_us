//The operational records: what running the Atlas keeps beside the graph, in DynamoDB tables (infrastructure/
//dynamodb_tables.json, and documentation/architecture/ADRs/hub_and_spokes.md). Accounts, one-time codes, checkouts,
//keys, switches, feedback, email replies, and the data API's organization accounts, keys and usage. DynamoDB on AWS,
//and DynamoDB Local at DYNAMODB_ENDPOINT on a laptop. Each item is a flat set of attributes, read through `Item`.
//Times are kept as UTC text to the millisecond (`stamp`), so comparing two is comparing their text
use std::{collections::HashMap, env, fmt::Display};

use aws_sdk_dynamodb::{Client, error::{ProvideErrorMetadata, SdkError}, types::AttributeValue};
use chrono::{DateTime, SecondsFormat, Utc};

pub use aws_sdk_dynamodb::types::AttributeValue as Value;

//the hub's tables
pub const ACCOUNTS: &str = "atlas-accounts";
pub const PHONE_CODES: &str = "atlas-phone-codes";
pub const CHECKOUTS: &str = "atlas-checkouts";
pub const API_KEYS: &str = "atlas-api-keys";
pub const FLAGS: &str = "atlas-flags";
pub const FEEDBACK: &str = "atlas-feedback";
pub const EMAIL_REPLIES: &str = "atlas-email-replies";
//the data spoke's
pub const ORGANIZATION_ACCOUNTS: &str = "atlas-organization-accounts";
pub const ORGANIZATION_KEYS: &str = "atlas-organization-keys";
pub const USAGE: &str = "atlas-usage";

//DynamoDB in the region of `aws`, or the one at DYNAMODB_ENDPOINT when it's set
pub fn client(aws: &aws_config::SdkConfig) -> Client {
    match env::var("DYNAMODB_ENDPOINT") {
        Ok(url) => Client::from_conf(aws_sdk_dynamodb::config::Builder::from(aws).endpoint_url(url).build()),
        Err(_) => Client::new(aws),
    }
}

//an item, as DynamoDB gives it back
#[derive(Debug, Clone, Default)]
pub struct Item(pub HashMap<String, AttributeValue>);

impl Item {
    pub fn str(&self, name: &str) -> Option<String> {
        self.0.get(name).and_then(|v| v.as_s().ok()).cloned()
    }

    //a number, or 0 when it isn't there
    pub fn int(&self, name: &str) -> i64 {
        self.0.get(name).and_then(|v| v.as_n().ok()).and_then(|n| n.parse().ok()).unwrap_or(0)
    }

    //a yes or no, or no when it isn't there
    pub fn bool(&self, name: &str) -> bool {
        self.0.get(name).and_then(|v| v.as_bool().ok()).copied().unwrap_or(false)
    }

    pub fn time(&self, name: &str) -> Option<DateTime<Utc>> {
        self.str(name).and_then(|t| t.parse().ok())
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }
}

pub fn s(value: impl Into<String>) -> AttributeValue {
    AttributeValue::S(value.into())
}

pub fn n(value: i64) -> AttributeValue {
    AttributeValue::N(value.to_string())
}

pub fn b(value: bool) -> AttributeValue {
    AttributeValue::Bool(value)
}

//a time as it's kept, such as 2026-12-04T15:20:01.123Z
pub fn stamp(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn now() -> String {
    stamp(Utc::now())
}

//a time as the attribute DynamoDB's time to live reads: seconds since 1970
pub fn expires(time: DateTime<Utc>) -> AttributeValue {
    n(time.timestamp())
}

//whether a write was turned down by its condition
pub fn condition_failed<E: ProvideErrorMetadata, R>(e: &SdkError<E, R>) -> bool {
    matches!(e.code(), Some("ConditionalCheckFailedException" | "TransactionCanceledException"))
}

//a DynamoDB error, with what it said
pub fn error<E: std::error::Error + Send + Sync + 'static, R: std::fmt::Debug + Send + Sync + 'static>(e: SdkError<E, R>) -> crate::BoxError
where
    SdkError<E, R>: Display,
{
    aws_sdk_dynamodb::error::DisplayErrorContext(e).to_string().into()
}

//the item with this key in a table, if there is one
pub async fn get(db: &Client, table: &str, key: &[(&str, AttributeValue)]) -> Result<Option<Item>, crate::BoxError> {
    let found = db.get_item().table_name(table)
        .set_key(Some(key.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()))
        .consistent_read(true)
        .send().await.map_err(error)?;
    Ok(found.item.map(Item))
}

//every item a query of an index (or the table, when `index` is None) finds, following its pages
pub async fn query(
    db: &Client,
    table: &str,
    index: Option<&str>,
    condition: &str,
    values: &[(&str, AttributeValue)],
    newest_first: bool,
) -> Result<Vec<Item>, crate::BoxError> {
    let mut items = Vec::new();
    let mut start = None;
    loop {
        let page = db.query().table_name(table).set_index_name(index.map(str::to_string))
            .key_condition_expression(condition)
            .set_expression_attribute_values(Some(values.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()))
            .set_expression_attribute_names(names(condition))
            .scan_index_forward(!newest_first)
            .set_exclusive_start_key(start)
            .send().await.map_err(error)?;
        items.extend(page.items.unwrap_or_default().into_iter().map(Item));
        match page.last_evaluated_key {
            Some(key) if !key.is_empty() => start = Some(key),
            _ => return Ok(items),
        }
    }
}

//every item in a table. For the small tables a job reads whole, such as the organization accounts
pub async fn scan(db: &Client, table: &str) -> Result<Vec<Item>, crate::BoxError> {
    let mut items = Vec::new();
    let mut start = None;
    loop {
        let page = db.scan().table_name(table).set_exclusive_start_key(start).send().await.map_err(error)?;
        items.extend(page.items.unwrap_or_default().into_iter().map(Item));
        match page.last_evaluated_key {
            Some(key) if !key.is_empty() => start = Some(key),
            _ => return Ok(items),
        }
    }
}

//the attribute names an expression uses as #name, each standing for itself. DynamoDB reserves many plain words
//(name, hour, status, key), so every expression here names attributes with #
pub fn names(expression: &str) -> Option<HashMap<String, String>> {
    let found: HashMap<String, String> = expression.split(|c: char| !(c.is_alphanumeric() || c == '#' || c == '_'))
        .filter_map(|word| word.strip_prefix('#'))
        .filter(|name| !name.is_empty())
        .map(|name| (format!("#{name}"), name.to_string()))
        .collect();
    (!found.is_empty()).then_some(found)
}

//`SET #a = :a, #b = :b` for these attributes, with the values for it
pub fn set_expression(values: &[(&str, AttributeValue)]) -> (String, HashMap<String, AttributeValue>) {
    let sets: Vec<String> = values.iter().map(|(name, _)| format!("#{name} = :{name}")).collect();
    let bound = values.iter().map(|(name, value)| (format!(":{name}"), value.clone())).collect();
    (format!("SET {}", sets.join(", ")), bound)
}
