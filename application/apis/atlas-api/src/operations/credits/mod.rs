//credits, which pay for the premium features: Atlas's written summaries, such as the abilities summary and the personality
//report. Everyone starts with some free, and buys more as a pack, or subscribes for unlimited use while the subscription
//is paid. Buying goes through Stripe Checkout, and a checkout is settled when the person comes back from it, or the next
//time their credits are read if they never did. Credits, the subscription and each paid write's state are kept on the
//person's account (atlas_shared::accounts), and each checkout in the atlas-checkouts table. See
//documentation/architecture/credits.md
use atlas_shared::{
    accounts,
    store::{self, ACCOUNTS, CHECKOUTS, Item, condition_failed, n, now, s},
    stripe::Stripe,
};
use aws_sdk_dynamodb::types::{TransactWriteItem, Update};
use axum::{Json, Router, extract::State, http::StatusCode, routing::{get, post}};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{operations::auth::AuthUser, helpers::jobs::BoxError, state::AppState};

//how many credits a new account starts with
pub const FREE_CREDITS: i64 = 3;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(get_balance))
        .route("/checkout", post(checkout))
        .route("/confirm", post(confirm))
        .route("/portal", post(portal))
}

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn stripe(state: &AppState) -> Result<&Stripe, (StatusCode, String)> {
    state.stripe.as_ref().ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "Buying credits isn't set up here.".to_string()))
}

//a price as it's shown, such as 3.00 usd
#[derive(Serialize)]
struct Price {
    amount: i64, //in the currency's smallest unit, such as cents
    currency: String,
}

//what's for sale
#[derive(Serialize)]
struct ForSale {
    pack_credits: i64,
    pack: Price,
    subscription: Price, //a month
}

#[derive(Serialize)]
pub struct Balance {
    credits: i64,
    subscribed_until: Option<String>, //when their subscription's paid period ends, while it hasn't
    has_customer: bool, //whether they've bought anything, so the portal has something to show
    for_sale: Option<ForSale>, //None when buying isn't set up
}

//their account, which every signed in person has
async fn account(state: &AppState, person_id: &str) -> Result<Item, (StatusCode, String)> {
    accounts::get(&state.db, person_id).await.map_err(internal)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "That person doesn't exist.".to_string()))
}

//whether an account's subscription is paid up now
fn paid_up(account: &Item) -> bool {
    account.time("subscribedUntil").is_some_and(|until| until > Utc::now())
}

async fn balance(state: &AppState, person_id: &str) -> Result<Balance, (StatusCode, String)> {
    settle_pending(state, person_id).await;
    let account = account(state, person_id).await?;
    let for_sale = match &state.stripe {
        Some(stripe) => match stripe.prices().await {
            Ok(prices) => Some(ForSale {
                pack_credits: prices.pack.credits().unwrap_or_default(), //prices() only gives back a pack that has them
                pack: Price { amount: prices.pack.unit_amount, currency: prices.pack.currency },
                subscription: Price { amount: prices.subscription.unit_amount, currency: prices.subscription.currency },
            }),
            Err(e) => {
                tracing::error!("couldn't read the prices from stripe: {e}");
                None
            }
        },
        None => None,
    };
    Ok(Balance {
        credits: account.int("credits"),
        subscribed_until: paid_up(&account).then(|| account.str("subscribedUntil")).flatten(),
        has_customer: account.has("stripeCustomerId"),
        for_sale,
    })
}

//the logged in user's credits, and what they can buy
async fn get_balance(State(state): State<AppState>, user: AuthUser) -> Result<Json<Balance>, (StatusCode, String)> {
    Ok(Json(balance(&state, &user.person_id).await?))
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Pack,
    Subscription,
}

#[derive(Deserialize)]
struct CheckoutRequest {
    kind: Kind,
}

#[derive(Serialize)]
struct Redirect {
    url: String,
}

//starts a Stripe checkout for a pack or the subscription, and gives back the page to send them to
async fn checkout(State(state): State<AppState>, user: AuthUser, Json(body): Json<CheckoutRequest>) -> Result<Json<Redirect>, (StatusCode, String)> {
    let stripe = stripe(&state)?;
    let account = account(&state, &user.person_id).await?;
    if body.kind == Kind::Subscription && paid_up(&account) {
        return Err((StatusCode::BAD_REQUEST, "You're already subscribed.".to_string()));
    }

    let customer = account.str("stripeCustomerId");
    let session = stripe.create_checkout(&user.person_id, body.kind == Kind::Subscription, customer.as_deref()).await.map_err(internal)?;
    let url = session.url.ok_or_else(|| internal("stripe made a checkout with no url"))?;
    //open until it's settled, which `openFor` indexes by person
    state.db.put_item().table_name(CHECKOUTS)
        .item("id", s(session.id))
        .item("personId", s(user.person_id.as_str()))
        .item("openFor", s(user.person_id.as_str()))
        .item("kind", s(if body.kind == Kind::Subscription { "subscription" } else { "pack" }))
        .item("createdAt", s(now()))
        .send().await.map_err(|e| internal(store::error(e)))?;
    Ok(Json(Redirect { url }))
}

#[derive(Deserialize)]
struct ConfirmRequest {
    checkout: String, //the Stripe Checkout Session's id, which Stripe sends them back with
}

//settles the checkout they've come back from, and gives back their credits
async fn confirm(State(state): State<AppState>, user: AuthUser, Json(body): Json<ConfirmRequest>) -> Result<Json<Balance>, (StatusCode, String)> {
    settle(&state, stripe(&state)?, &user.person_id, &body.checkout).await.map_err(internal)?;
    Ok(Json(balance(&state, &user.person_id).await?))
}

//Stripe's page for managing or canceling their subscription
async fn portal(State(state): State<AppState>, user: AuthUser) -> Result<Json<Redirect>, (StatusCode, String)> {
    let stripe = stripe(&state)?;
    let customer = account(&state, &user.person_id).await?.str("stripeCustomerId")
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "You haven't bought anything yet.".to_string()))?;
    Ok(Json(Redirect { url: stripe.portal(&customer).await.map_err(internal)? }))
}

//adds what a finished checkout bought, once. The checkout must be the person's, both in the table and at Stripe. One
//that ran out without being paid is dropped, and one still open is left for later. Marking the checkout settled and
//adding to the account are one transaction, conditional on the checkout being open, so it adds once
async fn settle(state: &AppState, stripe: &Stripe, person_id: &str, checkout_id: &str) -> Result<(), BoxError> {
    let session = stripe.checkout(checkout_id).await?;
    if session.client_reference_id.as_deref() != Some(person_id) {
        return Err(format!("checkout {checkout_id} isn't for person {person_id}").into());
    }
    let open = "attribute_exists(id) AND attribute_not_exists(#settledAt) AND #personId = :personId";
    let account_update = match (session.status.as_deref(), &session.subscription) {
        (Some("complete"), Some(subscription)) => {
            let end = subscription.period_end().ok_or("the subscription has no period")?;
            let end = DateTime::from_timestamp(end, 0).ok_or("the subscription's period isn't a time")?;
            let mut update = Update::builder().table_name(ACCOUNTS).key("personId", s(person_id))
                .update_expression("SET #stripeSubscriptionId = :subscription, #subscribedUntil = :until")
                .expression_attribute_names("#stripeSubscriptionId", "stripeSubscriptionId")
                .expression_attribute_names("#subscribedUntil", "subscribedUntil")
                .expression_attribute_values(":subscription", s(subscription.id.as_str()))
                .expression_attribute_values(":until", s(store::stamp(end)));
            if let Some(customer) = &session.customer {
                update = update.update_expression("SET #stripeSubscriptionId = :subscription, #subscribedUntil = :until, #stripeCustomerId = :customer")
                    .expression_attribute_names("#stripeCustomerId", "stripeCustomerId")
                    .expression_attribute_values(":customer", s(customer.as_str()));
            }
            update
        }
        (Some("complete"), None) => {
            let mut update = Update::builder().table_name(ACCOUNTS).key("personId", s(person_id))
                .update_expression("ADD #credits :credits")
                .expression_attribute_names("#credits", "credits")
                .expression_attribute_values(":credits", n(session.credits()));
            if let Some(customer) = &session.customer {
                update = update.update_expression("ADD #credits :credits SET #stripeCustomerId = :customer")
                    .expression_attribute_names("#stripeCustomerId", "stripeCustomerId")
                    .expression_attribute_values(":customer", s(customer.as_str()));
            }
            update
        }
        (Some("expired"), _) => {
            let dropped = state.db.delete_item().table_name(CHECKOUTS).key("id", s(checkout_id))
                .condition_expression(open)
                .expression_attribute_names("#settledAt", "settledAt")
                .expression_attribute_names("#personId", "personId")
                .expression_attribute_values(":personId", s(person_id))
                .send().await;
            return match dropped {
                Err(e) if !condition_failed(&e) => Err(store::error(e)),
                _ => Ok(()),
            };
        }
        _ => return Ok(()),
    };
    let checkout = Update::builder().table_name(CHECKOUTS).key("id", s(checkout_id))
        .update_expression("SET #settledAt = :now REMOVE #openFor")
        .condition_expression(open)
        .expression_attribute_names("#settledAt", "settledAt")
        .expression_attribute_names("#openFor", "openFor")
        .expression_attribute_names("#personId", "personId")
        .expression_attribute_values(":now", s(now()))
        .expression_attribute_values(":personId", s(person_id))
        .build()?;
    let settled = state.db.transact_write_items()
        .transact_items(TransactWriteItem::builder().update(checkout).build())
        .transact_items(TransactWriteItem::builder().update(account_update.build()?).build())
        .send().await;
    match settled {
        //settled already, by another read of the same checkout
        Err(e) if condition_failed(&e) => Ok(()),
        Err(e) => Err(store::error(e)),
        Ok(_) => Ok(()),
    }
}

//settles any checkout they never came back from, and checks a subscription whose paid period has ended with Stripe,
//which extends it when it's been paid again and ends it when it's been canceled. Stripe being down never stops anyone
//spending what they already have, so this only logs
async fn settle_pending(state: &AppState, person_id: &str) {
    let Some(stripe) = &state.stripe else { return };
    let pending = async {
        let open = store::query(&state.db, CHECKOUTS, Some("open"), "#openFor = :personId", &[(":personId", s(person_id))], false).await?;
        for id in open.iter().filter_map(|checkout| checkout.str("id")) {
            if let Err(e) = settle(state, stripe, person_id, &id).await {
                tracing::error!("couldn't settle checkout {id}: {e}");
            }
        }
        let Some(account) = accounts::get(&state.db, person_id).await? else { return Ok(()) };
        let lapsed = account.str("stripeSubscriptionId").filter(|_| account.time("subscribedUntil").is_some_and(|until| until <= Utc::now()));
        if let Some(id) = lapsed {
            let subscription = stripe.subscription(&id).await?;
            match subscription.period_end().and_then(|end| DateTime::from_timestamp(end, 0)) {
                Some(end) if subscription.live() => {
                    accounts::set(&state.db, person_id, &[("subscribedUntil", s(store::stamp(end)))]).await?;
                }
                _ if matches!(subscription.status.as_str(), "canceled" | "incomplete_expired") => {
                    accounts::remove(&state.db, person_id, &["stripeSubscriptionId", "subscribedUntil"]).await?;
                }
                _ => {} //unpaid for now, which Stripe may still collect
            }
        }
        Ok::<_, BoxError>(())
    };
    if let Err(e) = pending.await {
        tracing::error!("couldn't settle with stripe: {e}");
    }
}

//whether they're subscribed now, for what only the subscription gives, such as their agents reading their Atlas. A
//subscription whose paid period has ended is checked with Stripe first, so one that renewed still counts
pub async fn subscribed(state: &AppState, person_id: &str) -> Result<bool, (StatusCode, String)> {
    settle_pending(state, person_id).await;
    Ok(accounts::get(&state.db, person_id).await.map_err(internal)?.is_some_and(|account| paid_up(&account)))
}

//what someone without a subscription is told when they ask for agent access
pub const AGENTS_NEED_SUBSCRIPTION: &str =
    "Connecting your agents comes with the Unlimited subscription. Subscribe on the Credits page, then make a key.";

//spends a credit on a paid write of `feature`, such as abilitiesSummary, unless they're subscribed, and marks it asked
//for (atlas_shared::accounts::spend). Out of credits is a 402
pub async fn spend(state: &AppState, person_id: &str, feature: &str) -> Result<(), (StatusCode, String)> {
    settle_pending(state, person_id).await;
    match accounts::spend(&state.db, person_id, feature).await.map_err(internal)? {
        true => Ok(()),
        false => Err((StatusCode::PAYMENT_REQUIRED, "You're out of credits. Get more and I'll write it up.".to_string())),
    }
}

//marks a paid write failed, as when its job couldn't be queued, and gives back the credit spent on it, once
pub async fn failed(state: &AppState, person_id: &str, feature: &str) -> Result<(), (StatusCode, String)> {
    accounts::fail(&state.db, person_id, feature).await.map_err(internal)
}

//where a paid write is, from its state on the account and `written`, when the graph says it was last written. A credit
//spent on one that couldn't be written goes back here, which covers a job that never ran as well as one that failed
pub async fn work(state: &AppState, person_id: &str, feature: &str, written: Option<DateTime<Utc>>, writing_minutes: i64) -> Result<accounts::Work, (StatusCode, String)> {
    let account = account(state, person_id).await?;
    let mut work = accounts::work(&account, feature, written, writing_minutes);
    if work.charged && work.asked && !work.writing {
        accounts::refund(&state.db, person_id, feature).await.map_err(internal)?;
        work.charged = false;
    }
    Ok(work)
}
