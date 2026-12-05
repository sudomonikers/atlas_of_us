//One-time codes that show a person has a phone: the one they sign up with (POST /auth/send-code, taken back by creating
//the account) or the one on the account whose password they're resetting (POST /auth/send-reset-code, taken back by
//resetting it). The code is 6 digits, texted through AWS End User Messaging Notify (infrastructure/sms.tf). Each
//number has one code at a time in the atlas-phone-codes table, replaced by the next one sent, and gone on its own a
//day after the first of the day's sends. Without
//NOTIFY_CONFIGURATION_ID, as when running locally, nothing is texted and the code comes back in the response
use std::collections::HashMap;

use atlas_shared::store::{self, Item, PHONE_CODES, condition_failed, expires, n, s, stamp};
use aws_sdk_pinpointsmsvoicev2::{error::SdkError, operation::send_notify_text_message::SendNotifyTextMessageError};
use axum::{Json, extract::State, http::StatusCode};
use chrono::{DateTime, Duration, Utc};
use neo4rs::query;
use serde::{Deserialize, Serialize};

use super::normalize_phone;
use crate::state::AppState;

const MINUTES_VALID: i64 = 10;
const MAX_TRIES: i64 = 5; //wrong codes before it has to be sent again
const RESEND_SECONDS: i64 = 30;
const MAX_SENDS_A_DAY: i64 = 5; //to one number

//Notify and the configuration codes are sent through
#[derive(Clone)]
pub struct Notify {
    pub client: aws_sdk_pinpointsmsvoicev2::Client,
    pub configuration_id: String,
}

#[derive(Deserialize)]
pub struct SendCodePayload {
    phone: String,
}

#[derive(Serialize)]
pub struct SentCode {
    expires_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>, //only when Notify isn't set up, for testing locally
}

//a code for signing up, to a phone no account has
pub async fn send_code(
    State(state): State<AppState>,
    Json(body): Json<SendCodePayload>,
) -> Result<Json<SentCode>, (StatusCode, String)> {
    let phone = normalize_phone(&body.phone)?;
    if has_account(&state, &phone).await? {
        return Err((StatusCode::CONFLICT, "There's already an account with that phone number.".to_string()));
    }
    send(&state, phone).await
}

//a code for resetting a password, to the phone of an account
pub async fn send_reset_code(
    State(state): State<AppState>,
    Json(body): Json<SendCodePayload>,
) -> Result<Json<SentCode>, (StatusCode, String)> {
    let phone = normalize_phone(&body.phone)?;
    if !has_account(&state, &phone).await? {
        return Err((StatusCode::NOT_FOUND, "There's no account with that phone number.".to_string()));
    }
    send(&state, phone).await
}

async fn has_account(state: &AppState, phone: &str) -> Result<bool, (StatusCode, String)> {
    let internal = |e: &dyn std::fmt::Display| {
        tracing::error!("{e}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
    };
    let mut rows = state.graph.execute(query("MATCH (p:Person {phone: $phone}) RETURN p.id AS id")
        .param("phone", phone)).await.map_err(|e| internal(&e))?;
    Ok(rows.next().await.map_err(|e| internal(&e))?.is_some())
}

async fn send(state: &AppState, phone: String) -> Result<Json<SentCode>, (StatusCode, String)> {
    let internal = |e: &dyn std::fmt::Display| {
        tracing::error!("{e}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
    };
    //a v4 uuid's random bits, from the OS's secure generator
    let code = format!("{:06}", uuid::Uuid::new_v4().as_u128() % 1_000_000);

    //a new code replaces the last one, unless the last was sent moments ago or the number has had its day's codes.
    //A day's sends are counted from the first of them. The write is conditional on the code read, so two sends at once
    //can't both go
    let last = store::get(&state.db, PHONE_CODES, &[("phone", s(phone.as_str()))]).await.map_err(|e| internal(&e))?;
    let now = Utc::now();
    let last_sent = last.as_ref().and_then(|c| c.time("sentAt"));
    if last_sent.is_some_and(|sent| sent > now - Duration::seconds(RESEND_SECONDS)) {
        return Err(too_soon());
    }
    let day_start = last.as_ref().and_then(|c| c.time("dayStart")).filter(|start| *start > now - Duration::days(1));
    let sends_today = if day_start.is_some() { last.as_ref().map_or(0, |c| c.int("sendsToday")) } else { 0 };
    if sends_today >= MAX_SENDS_A_DAY {
        return Err((StatusCode::TOO_MANY_REQUESTS, "That number has had all its codes for today. Try again tomorrow.".to_string()));
    }
    let day_start = day_start.unwrap_or(now);
    let expires_at = now + Duration::minutes(MINUTES_VALID);
    let mut put = state.db.put_item().table_name(PHONE_CODES)
        .item("phone", s(phone.as_str()))
        .item("code", s(code.as_str()))
        .item("tries", n(0))
        .item("sentAt", s(stamp(now)))
        .item("expiresAt", s(stamp(expires_at)))
        .item("dayStart", s(stamp(day_start)))
        .item("sendsToday", n(sends_today + 1))
        .item("ttl", expires(day_start + Duration::days(1)));
    put = match last.as_ref().and_then(|c| c.str("sentAt")) {
        Some(sent) => put.condition_expression("#sentAt = :sent").expression_attribute_names("#sentAt", "sentAt")
            .expression_attribute_values(":sent", s(sent)),
        None => put.condition_expression("attribute_not_exists(phone)"),
    };
    match put.send().await {
        Ok(_) => {}
        Err(e) if condition_failed(&e) => return Err(too_soon()),
        Err(e) => return Err(internal(&store::error(e))),
    }

    let Some(notify) = &state.notify else {
        tracing::info!(code, "NOTIFY_CONFIGURATION_ID isn't set, so the code isn't texted");
        return Ok(Json(SentCode { expires_at, code: Some(code) }));
    };
    notify.client.send_notify_text_message()
        .notify_configuration_id(&notify.configuration_id)
        .destination_phone_number(&phone)
        .set_template_variables(Some(HashMap::from([
            ("code".to_string(), code),
            ("time".to_string(), MINUTES_VALID.to_string()),
        ])))
        .time_to_live((MINUTES_VALID * 60) as i32)
        .send()
        .await
        .map_err(|e| match e {
            //a number Notify can't text, such as one outside the countries it's set up for
            SdkError::ServiceError(ref s) if matches!(s.err(), SendNotifyTextMessageError::ValidationException(_)) => {
                tracing::warn!("{}", aws_sdk_pinpointsmsvoicev2::error::DisplayErrorContext(&e));
                (StatusCode::BAD_REQUEST, "We can't text that number. Codes go to mobile numbers in the US and Canada.".to_string())
            }
            e => internal(&aws_sdk_pinpointsmsvoicev2::error::DisplayErrorContext(e)),
        })?;
    Ok(Json(SentCode { expires_at, code: None }))
}

fn too_soon() -> (StatusCode, String) {
    (StatusCode::TOO_MANY_REQUESTS, format!("A code is on its way. Give it {RESEND_SECONDS} seconds before asking for another."))
}

//whether the code is the one last sent to the phone, while it's still good. A wrong code counts against it. The code is
//removed once the account is made or the password reset, so one that fails for another reason can use it again
pub async fn check_code(state: &AppState, phone: &str, code: &str) -> Result<(), (StatusCode, String)> {
    let internal = |e: &dyn std::fmt::Display| {
        tracing::error!("{e}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
    };
    let refused = |message: &str| Err((StatusCode::BAD_REQUEST, message.to_string()));
    let Some(sent): Option<Item> = store::get(&state.db, PHONE_CODES, &[("phone", s(phone))]).await.map_err(|e| internal(&e))? else {
        return refused("Send a code to your phone first, then enter it here.");
    };
    if sent.time("expiresAt").is_none_or(|at| at <= Utc::now()) {
        return refused("That code has expired. Send a new one.");
    }
    if sent.int("tries") >= MAX_TRIES {
        return refused("That's too many wrong codes. Send a new one.");
    }
    if sent.str("code").as_deref() != Some(code.trim()) {
        //counted against the code that was checked, unless a new one has been sent since
        let counted = state.db.update_item().table_name(PHONE_CODES).key("phone", s(phone))
            .update_expression("ADD #tries :one")
            .condition_expression("#sentAt = :sent")
            .expression_attribute_names("#tries", "tries")
            .expression_attribute_names("#sentAt", "sentAt")
            .expression_attribute_values(":one", n(1))
            .expression_attribute_values(":sent", s(sent.str("sentAt").unwrap_or_default()))
            .send().await;
        if let Err(e) = counted && !condition_failed(&e) {
            return Err(internal(&store::error(e)));
        }
        return refused("That code doesn't match the one we texted. Check it and try again.");
    }
    Ok(())
}
