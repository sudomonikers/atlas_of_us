//Accounts: the operational side of a person with an account, in the atlas-accounts table, one item per Person keyed by
//their id (documentation/architecture/ADRs/hub_and_spokes.md). What they're known by lives on their Person in the
//graph; what running the Atlas keeps about them lives here:
//
//- `cognitoSub`: the Cognito user they sign in as, indexed by `bySub`
//- `admin`: set by hand, unlocks the admin pages
//- `credits`, `subscribedUntil`, `stripeCustomerId`, `stripeSubscriptionId`: what they've paid for (atlas-api's credits)
//- settings, such as `abilitiesIntroSeen`: which intros they've seen and notes they've turned off
//- for each paid write, a feature such as `abilitiesSummary`: `<feature>AskedAt`, `<feature>FailedAt` and
//  `<feature>Charged`, whether a credit was spent on the last ask and not given back yet
//- for each running job, a kind such as `personalityScoring`: `<kind>JobId` and `<kind>StartedAt`
//- `apiKeys`: how many keys they have for their own agents
use aws_sdk_dynamodb::Client;

use crate::{
    BoxError,
    store::{self, ACCOUNTS, Item, Value, b, condition_failed, error, n, now, s},
};

pub async fn get(db: &Client, person_id: &str) -> Result<Option<Item>, BoxError> {
    store::get(db, ACCOUNTS, &[("personId", s(person_id))]).await
}

//the id of the Person whose account signs in as a Cognito user
pub async fn person_for_sub(db: &Client, sub: &str) -> Result<Option<String>, BoxError> {
    let found = store::query(db, ACCOUNTS, Some("bySub"), "#cognitoSub = :sub", &[(":sub", s(sub))], false).await?;
    Ok(found.first().and_then(|item| item.str("personId")))
}

//makes the account of a new Person, with the credits everyone starts with
pub async fn create(db: &Client, person_id: &str, sub: &str, credits: i64) -> Result<(), BoxError> {
    db.put_item().table_name(ACCOUNTS)
        .item("personId", s(person_id))
        .item("cognitoSub", s(sub))
        .item("credits", n(credits))
        .item("createdAt", s(now()))
        .condition_expression("attribute_not_exists(personId)")
        .send().await.map_err(error)?;
    Ok(())
}

pub async fn delete(db: &Client, person_id: &str) -> Result<(), BoxError> {
    db.delete_item().table_name(ACCOUNTS).key("personId", s(person_id)).send().await.map_err(error)?;
    Ok(())
}

//sets attributes on an account that exists. Gives back the account as it is after, or None when there's no account
pub async fn set(db: &Client, person_id: &str, values: &[(&str, Value)]) -> Result<Option<Item>, BoxError> {
    let (expression, bound) = store::set_expression(values);
    let updated = db.update_item().table_name(ACCOUNTS).key("personId", s(person_id))
        .update_expression(&expression)
        .set_expression_attribute_names(store::names(&expression))
        .set_expression_attribute_values(Some(bound))
        .condition_expression("attribute_exists(personId)")
        .return_values(aws_sdk_dynamodb::types::ReturnValue::AllNew)
        .send().await;
    match updated {
        Ok(updated) => Ok(updated.attributes.map(Item)),
        Err(e) if condition_failed(&e) => Ok(None),
        Err(e) => Err(error(e)),
    }
}

//takes attributes off an account
pub async fn remove(db: &Client, person_id: &str, names: &[&str]) -> Result<(), BoxError> {
    let expression = format!("REMOVE {}", names.iter().map(|name| format!("#{name}")).collect::<Vec<_>>().join(", "));
    let removed = db.update_item().table_name(ACCOUNTS).key("personId", s(person_id))
        .update_expression(&expression)
        .set_expression_attribute_names(store::names(&expression))
        .condition_expression("attribute_exists(personId)")
        .send().await;
    match removed {
        Ok(_) => Ok(()),
        Err(e) if condition_failed(&e) => Ok(()),
        Err(e) => Err(error(e)),
    }
}

//whether they're an admin
pub async fn is_admin(db: &Client, person_id: &str) -> Result<bool, BoxError> {
    Ok(get(db, person_id).await?.is_some_and(|account| account.bool("admin")))
}

//spends a credit on a paid write of `feature`, unless they're subscribed, and marks it asked for: sets
//<feature>AskedAt, and <feature>Charged when a credit was spent, so refund can give it back. False when they're out of
//credits. Each try is one conditional update, so two asks at once can't spend the same credit
pub async fn spend(db: &Client, person_id: &str, feature: &str) -> Result<bool, BoxError> {
    let asked = format!("{feature}AskedAt");
    let charged = format!("{feature}Charged");
    let subscribed = db.update_item().table_name(ACCOUNTS).key("personId", s(person_id))
        .update_expression(format!("SET #{asked} = :now, #{charged} = :false"))
        .set_expression_attribute_names(store::names(&format!("#{asked} #{charged} #subscribedUntil")))
        .expression_attribute_values(":now", s(now()))
        .expression_attribute_values(":false", b(false))
        .condition_expression("#subscribedUntil > :now")
        .send().await;
    match subscribed {
        Ok(_) => return Ok(true),
        Err(e) if condition_failed(&e) => {}
        Err(e) => return Err(error(e)),
    }
    let paid = db.update_item().table_name(ACCOUNTS).key("personId", s(person_id))
        .update_expression(format!("SET #credits = #credits - :one, #{asked} = :now, #{charged} = :true"))
        .set_expression_attribute_names(store::names(&format!("#credits #{asked} #{charged}")))
        .expression_attribute_values(":now", s(now()))
        .expression_attribute_values(":one", n(1))
        .expression_attribute_values(":true", b(true))
        .condition_expression("#credits >= :one")
        .send().await;
    match paid {
        Ok(_) => Ok(true),
        Err(e) if condition_failed(&e) => Ok(false),
        Err(e) => Err(error(e)),
    }
}

//gives back the credit spent on a feature's last ask, when it couldn't be done. Only once, however often it's called
pub async fn refund(db: &Client, person_id: &str, feature: &str) -> Result<(), BoxError> {
    let charged = format!("{feature}Charged");
    let refunded = db.update_item().table_name(ACCOUNTS).key("personId", s(person_id))
        .update_expression(format!("SET #credits = #credits + :one, #{charged} = :false"))
        .set_expression_attribute_names(store::names(&format!("#credits #{charged}")))
        .expression_attribute_values(":one", n(1))
        .expression_attribute_values(":true", b(true))
        .expression_attribute_values(":false", b(false))
        .condition_expression(format!("#{charged} = :true"))
        .send().await;
    match refunded {
        Ok(_) => Ok(()),
        Err(e) if condition_failed(&e) => Ok(()),
        Err(e) => Err(error(e)),
    }
}

//marks a paid write of `feature` failed, and gives back the credit spent on it, once
pub async fn fail(db: &Client, person_id: &str, feature: &str) -> Result<(), BoxError> {
    refund(db, person_id, feature).await?;
    set(db, person_id, &[(&format!("{feature}FailedAt"), s(now()))]).await?;
    Ok(())
}

//marks a paid write of `feature` done: the credit spent on it stays spent
pub async fn done(db: &Client, person_id: &str, feature: &str) -> Result<(), BoxError> {
    set(db, person_id, &[(&format!("{feature}Charged"), b(false))]).await?;
    Ok(())
}

//where a paid write is, from when it was last asked for, written and failed. `written` comes from the graph, where the
//writing itself is kept with the person's profile
pub struct Work {
    pub writing: bool, //asked for, and still within the time it takes to write
    pub asked: bool, //asked for since it was last written
    pub charged: bool, //a credit was spent on the last ask, and not given back yet
}

pub fn work(account: &Item, feature: &str, written: Option<chrono::DateTime<chrono::Utc>>, writing_minutes: i64) -> Work {
    let asked = account.time(&format!("{feature}AskedAt"));
    let failed = account.time(&format!("{feature}FailedAt"));
    let since_written = asked.is_some_and(|asked| written.is_none_or(|written| asked > written));
    let writing = since_written
        && asked.is_some_and(|asked| failed.is_none_or(|failed| asked > failed)
            && asked > chrono::Utc::now() - chrono::Duration::minutes(writing_minutes));
    Work { writing, asked: since_written, charged: account.bool(&format!("{feature}Charged")) }
}

//marks a job of `kind`, such as personalityScoring, running for a person, unless one already is. One started more than
//`stale_minutes` ago counts as stopped. Gives back the new job's id, or None while another is running
pub async fn start_job(db: &Client, person_id: &str, kind: &str, stale_minutes: i64) -> Result<Option<String>, BoxError> {
    let id = uuid::Uuid::new_v4().to_string();
    let stale = store::stamp(chrono::Utc::now() - chrono::Duration::minutes(stale_minutes));
    let started = db.update_item().table_name(ACCOUNTS).key("personId", s(person_id))
        .update_expression(format!("SET #{kind}JobId = :id, #{kind}StartedAt = :now"))
        .condition_expression(format!("attribute_exists(personId) AND (attribute_not_exists(#{kind}StartedAt) OR #{kind}StartedAt < :stale)"))
        .set_expression_attribute_names(store::names(&format!("#{kind}JobId #{kind}StartedAt")))
        .expression_attribute_values(":id", s(id.as_str()))
        .expression_attribute_values(":now", s(now()))
        .expression_attribute_values(":stale", s(stale))
        .send().await;
    match started {
        Ok(_) => Ok(Some(id)),
        Err(e) if condition_failed(&e) => Ok(None),
        Err(e) => Err(error(e)),
    }
}

//marks the job `id` of `kind` stopped, whether or not it worked. A newer job of the same kind stays running
pub async fn finish_job(db: &Client, person_id: &str, kind: &str, id: &str) -> Result<(), BoxError> {
    let finished = db.update_item().table_name(ACCOUNTS).key("personId", s(person_id))
        .update_expression(format!("REMOVE #{kind}JobId, #{kind}StartedAt"))
        .condition_expression(format!("#{kind}JobId = :id"))
        .set_expression_attribute_names(store::names(&format!("#{kind}JobId #{kind}StartedAt")))
        .expression_attribute_values(":id", s(id))
        .send().await;
    match finished {
        Ok(_) => Ok(()),
        Err(e) if condition_failed(&e) => Ok(()),
        Err(e) => Err(error(e)),
    }
}

//whether a job of `kind` is running for the account, started within `stale_minutes`
pub fn job_running(account: &Item, kind: &str, stale_minutes: i64) -> bool {
    account.time(&format!("{kind}StartedAt"))
        .is_some_and(|started| started > chrono::Utc::now() - chrono::Duration::minutes(stale_minutes))
}
