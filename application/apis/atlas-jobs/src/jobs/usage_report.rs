//the hourly usage report of the data API (documentation/architecture/metering.md). An EventBridge schedule queues it
//once an hour (infrastructure/data_api.tf). Each call an organization's key makes adds one to that key's Usage for the
//hour; this sends each organization's finished, unreported hours to Stripe as one meter event each, then marks them
//reported. Stripe adds up a month's events and bills the organization on its metered price. An hour that can't be sent
//stays unreported and goes on the next run.
//Then it reads each billed organization's subscription from Stripe, and ends billing for one that's over, so the data
//API stops answering its keys until its owner sets billing up again
use std::env;

use chrono::{DateTime, Utc};
use neo4rs::{Graph, query};
use serde::Deserialize;

//the event name of the Stripe meter the metered price `api_calls` is billed on
const METER_EVENT: &str = "api_calls";
const STRIPE_API: &str = "https://api.stripe.com/v1";
//Stripe takes meter events up to 35 days old. Older hours are left, and logged
const OLDEST_DAYS: i64 = 35;

#[derive(Deserialize)]
pub struct ReportJob {}

//one organization's calls in one finished hour, across its keys
struct Hour {
    organization_id: String,
    customer: String,
    hour: DateTime<Utc>,
    calls: i64,
    usage_ids: Vec<String>,
}

pub async fn run(graph: &Graph, _job: ReportJob) {
    let Ok(key) = env::var("STRIPE_SECRET_KEY") else {
        tracing::error!("the usage report needs STRIPE_SECRET_KEY");
        return;
    };
    let http = reqwest::Client::new();
    report(graph, &http, &key).await;
    check_subscriptions(graph, &http, &key).await;
}

//sends every finished, unreported hour
async fn report(graph: &Graph, http: &reqwest::Client, key: &str) {
    let hours = match unreported(graph).await {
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
            Ok(()) => match mark_reported(graph, &hour.usage_ids).await {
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
async fn unreported(graph: &Graph) -> Result<Vec<Hour>, neo4rs::Error> {
    let mut rows = graph.execute(query("
        MATCH (o:Organization)-[:HAD_USAGE]->(u:Usage)
        WHERE u.reportedAt IS NULL AND u.hour < datetime.truncate('hour', datetime()) AND o.stripeCustomerId IS NOT NULL
        WITH o, u.hour AS hour, sum(u.calls) AS calls, collect(u.id) AS ids
        RETURN o.id AS organization_id, o.stripeCustomerId AS customer, toString(hour) AS hour, calls, ids
        ORDER BY hour
    ")).await?;
    let mut hours = Vec::new();
    while let Some(row) = rows.next().await? {
        let hour: String = row.get("hour")?;
        let Ok(hour) = hour.parse::<DateTime<Utc>>() else {
            tracing::error!(hour, "a Usage hour that isn't a time");
            continue;
        };
        hours.push(Hour {
            organization_id: row.get("organization_id")?,
            customer: row.get("customer")?,
            hour,
            calls: row.get("calls")?,
            usage_ids: row.get("ids")?,
        });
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
async fn check_subscriptions(graph: &Graph, http: &reqwest::Client, key: &str) {
    let mut rows = match graph.execute(query("
        MATCH (o:Organization) WHERE o.stripeSubscriptionId IS NOT NULL
        RETURN o.id AS organization_id, o.stripeSubscriptionId AS subscription
    ")).await {
        Ok(rows) => rows,
        Err(e) => return tracing::error!("couldn't read billed organizations: {e}"),
    };
    let mut billed: Vec<(String, String)> = Vec::new();
    loop {
        match rows.next().await {
            Ok(Some(row)) => match (row.get("organization_id"), row.get("subscription")) {
                (Ok(organization), Ok(subscription)) => billed.push((organization, subscription)),
                _ => tracing::error!("a billed organization without its ids"),
            },
            Ok(None) => break,
            Err(e) => return tracing::error!("couldn't read billed organizations: {e}"),
        }
    }
    let mut ended_billing = 0;
    for (organization_id, subscription) in billed {
        let status = match subscription_status(http, key, &subscription).await {
            Ok(status) => status,
            Err(e) => { tracing::error!(organization_id, subscription, "couldn't read the subscription: {e}"); continue }
        };
        if !ended(status.as_deref()) {
            continue;
        }
        let ended_now = graph.run(query("
            MATCH (o:Organization {id: $id, stripeSubscriptionId: $subscription})
            REMOVE o.stripeSubscriptionId, o.stripeSubscriptionItemId
        ").param("id", organization_id.as_str()).param("subscription", subscription.as_str())).await;
        match ended_now {
            Ok(()) => { tracing::info!(organization_id, subscription, status, "ended billing"); ended_billing += 1 }
            Err(e) => tracing::error!(organization_id, "couldn't end billing: {e}"),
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

async fn mark_reported(graph: &Graph, ids: &[String]) -> Result<(), neo4rs::Error> {
    graph.run(query("MATCH (u:Usage) WHERE u.id IN $ids SET u.reportedAt = datetime()").param("ids", ids.to_vec())).await
}
