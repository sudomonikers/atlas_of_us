//the hourly usage report of the data API (documentation/architecture/metering.md). An EventBridge schedule queues it
//once an hour (infrastructure/data_api.tf). Each call an organization's key makes adds one to the organization's hour in
//the atlas-usage table, indexed while it's unreported; this sends each finished, unreported hour to Stripe as one meter
//event, then marks it reported. Stripe adds up a month's events and bills the organization on its metered price. An hour that can't be sent
//stays unreported and goes on the next run.
//Then it reads each billed organization's subscription from Stripe, and ends billing for one that's over, so the data
//API stops answering its keys until its owner sets billing up again
use std::env;

use atlas_shared::store::{self, Item, ORGANIZATION_ACCOUNTS, USAGE, condition_failed, now, s};
use chrono::{DateTime, DurationRound, TimeDelta, Utc};
use atlas_shared::graph::Graph;
use serde::Deserialize;

//the event name of the Stripe meter the metered price `api_calls` is billed on
const METER_EVENT: &str = "api_calls";
const STRIPE_API: &str = "https://api.stripe.com/v1";
//Stripe takes meter events up to 35 days old. Older hours are left, and logged
const OLDEST_DAYS: i64 = 35;

#[derive(Deserialize)]
pub struct ReportJob {}

//one organization's calls in one finished hour
struct Hour {
    organization_id: String,
    customer: String,
    hour: DateTime<Utc>,
    key: String, //the hour as it's kept, such as 2026-12-03T14:00:00Z
    calls: i64,
}

pub async fn run(_graph: &Graph, _job: ReportJob) {
    let Ok(key) = env::var("STRIPE_SECRET_KEY") else {
        tracing::error!("the usage report needs STRIPE_SECRET_KEY");
        return;
    };
    let http = reqwest::Client::new();
    let db = crate::db();
    report(db, &http, &key).await;
    check_subscriptions(db, &http, &key).await;
}

//sends every finished, unreported hour
async fn report(db: &aws_sdk_dynamodb::Client, http: &reqwest::Client, key: &str) {
    let hours = match unreported(db).await {
        Ok(hours) => hours,
        Err(e) => return tracing::error!("couldn't read unreported usage: {e}"),
    };
    let (mut sent, mut failed) = (0, 0);
    for hour in hours {
        if (Utc::now() - hour.hour).num_days() >= OLDEST_DAYS {
            tracing::error!(organization_id = hour.organization_id, hour = %hour.hour, calls = hour.calls, "usage too old for Stripe to take");
            failed += 1;
            continue;
        }
        match send(http, key, &hour).await {
            Ok(()) => match mark_reported(db, &hour).await {
                Ok(()) => sent += 1,
                //sent but not marked: the next run sends it again, and Stripe drops it by its identifier
                Err(e) => { tracing::error!(organization_id = hour.organization_id, "sent usage but couldn't mark it: {e}"); failed += 1 }
            },
            Err(e) => { tracing::error!(organization_id = hour.organization_id, hour = %hour.hour, "couldn't send usage: {e}"); failed += 1 }
        }
    }
    tracing::info!(sent, failed, "usage report");
}

//every organization's finished hours that haven't been sent, oldest first. An organization without a Stripe customer
//has had no calls answered, so it has none
async fn unreported(db: &aws_sdk_dynamodb::Client) -> Result<Vec<Hour>, atlas_shared::BoxError> {
    let this_hour = Utc::now().duration_trunc(TimeDelta::hours(1))?.format("%Y-%m-%dT%H:00:00Z").to_string();
    let found = store::query(db, USAGE, Some("unreported"), "#unreported = :yes AND #hour < :thisHour",
        &[(":yes", s("yes")), (":thisHour", s(this_hour))], false).await?;
    let mut customers = std::collections::HashMap::<String, Option<String>>::new();
    let mut hours = Vec::new();
    for usage in found {
        let (Some(organization_id), Some(key)) = (usage.str("organizationId"), usage.str("hour")) else { continue };
        let Ok(hour) = key.parse::<DateTime<Utc>>() else {
            tracing::error!(hour = key, "a usage hour that isn't a time");
            continue;
        };
        if !customers.contains_key(&organization_id) {
            let account = store::get(db, ORGANIZATION_ACCOUNTS, &[("organizationId", s(organization_id.as_str()))]).await?;
            customers.insert(organization_id.clone(), account.and_then(|a| a.str("stripeCustomerId")));
        }
        let Some(Some(customer)) = customers.get(&organization_id) else { continue };
        hours.push(Hour { customer: customer.clone(), calls: usage.int("calls"), organization_id, hour, key });
    }
    Ok(hours)
}

//one meter event for the hour. Its identifier is the organization and the hour, so Stripe counts it once however often
//it's sent. It's timestamped at the hour's last second: calls are answered only once billing is set up, so that second
//is always inside the subscription, and an hour a billing period starts in is billed to the new period
async fn send(http: &reqwest::Client, key: &str, hour: &Hour) -> Result<(), String> {
    let identifier = format!("{}@{}", hour.organization_id, hour.hour.format("%Y-%m-%dT%H"));
    let form = [
        ("event_name", METER_EVENT.to_string()),
        ("payload[stripe_customer_id]", hour.customer.clone()),
        ("payload[value]", hour.calls.to_string()),
        ("timestamp", (hour.hour.timestamp() + 3599).to_string()),
        ("identifier", identifier),
    ];
    let res = http.post(format!("{STRIPE_API}/billing/meter_events")).bearer_auth(key).form(&form).send().await
        .map_err(|e| e.to_string())?;
    if res.status().is_success() {
        return Ok(());
    }
    let status = res.status();
    let body = res.text().await.unwrap_or_default();
    //one sent before whose marking failed: Stripe already has it
    if body.contains("identifier") && body.contains("already") {
        return Ok(());
    }
    Err(format!("stripe answered {status}: {body}"))
}

//a subscription that's over: canceled, never paid at the start, or given up on after its retries. One that's past due
//keeps its keys answered while Stripe still tries the card. One Stripe no longer has is over too
fn ended(status: Option<&str>) -> bool {
    matches!(status, None | Some("canceled" | "incomplete_expired" | "unpaid"))
}

//reads each billed organization's subscription, and ends billing for one that's over. Its customer stays, so setting
//billing up again reuses it. A subscription Stripe can't be asked about now is left for the next run
async fn check_subscriptions(db: &aws_sdk_dynamodb::Client, http: &reqwest::Client, key: &str) {
    let accounts: Vec<Item> = match store::scan(db, ORGANIZATION_ACCOUNTS).await {
        Ok(accounts) => accounts,
        Err(e) => return tracing::error!("couldn't read billed organizations: {e}"),
    };
    let billed = accounts.iter().filter_map(|a| Some((a.str("organizationId")?, a.str("stripeSubscriptionId")?)));
    let mut ended_billing = 0;
    for (organization_id, subscription) in billed {
        let status = match subscription_status(http, key, &subscription).await {
            Ok(status) => status,
            Err(e) => { tracing::error!(organization_id, subscription, "couldn't read the subscription: {e}"); continue }
        };
        if !ended(status.as_deref()) {
            continue;
        }
        let ended_now = db.update_item().table_name(ORGANIZATION_ACCOUNTS).key("organizationId", s(organization_id.as_str()))
            .update_expression("REMOVE #stripeSubscriptionId, #stripeSubscriptionItemId")
            .condition_expression("#stripeSubscriptionId = :subscription")
            .expression_attribute_names("#stripeSubscriptionId", "stripeSubscriptionId")
            .expression_attribute_names("#stripeSubscriptionItemId", "stripeSubscriptionItemId")
            .expression_attribute_values(":subscription", s(subscription.as_str()))
            .send().await;
        match ended_now {
            Ok(_) => { tracing::info!(organization_id, subscription, status, "ended billing"); ended_billing += 1 }
            Err(e) if condition_failed(&e) => {} //billing was set up again meanwhile
            Err(e) => tracing::error!(organization_id, "couldn't end billing: {}", store::error(e)),
        }
    }
    tracing::info!(ended_billing, "subscriptions checked");
}

//a subscription's status, or None when Stripe no longer has it
async fn subscription_status(http: &reqwest::Client, key: &str, id: &str) -> Result<Option<String>, String> {
    #[derive(Deserialize)]
    struct Subscription { status: String }
    let res = http.get(format!("{STRIPE_API}/subscriptions/{id}")).bearer_auth(key).send().await.map_err(|e| e.to_string())?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !res.status().is_success() {
        return Err(format!("stripe answered {}", res.status()));
    }
    Ok(Some(res.json::<Subscription>().await.map_err(|e| e.to_string())?.status))
}

//the hour, out of the unreported index
async fn mark_reported(db: &aws_sdk_dynamodb::Client, hour: &Hour) -> Result<(), atlas_shared::BoxError> {
    db.update_item().table_name(USAGE)
        .key("organizationId", s(hour.organization_id.as_str()))
        .key("hour", s(hour.key.as_str()))
        .update_expression("SET #reportedAt = :now REMOVE #unreported")
        .expression_attribute_names("#reportedAt", "reportedAt")
        .expression_attribute_names("#unreported", "unreported")
        .expression_attribute_values(":now", s(now()))
        .send().await.map_err(store::error)?;
    Ok(())
}
