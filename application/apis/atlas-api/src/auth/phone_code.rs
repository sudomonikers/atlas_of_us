//One-time codes that show a person has a phone: the one they sign up with (POST /auth/send-code, taken back by creating
//the account) or the one on the account whose password they're resetting (POST /auth/send-reset-code, taken back by
//resetting it). The code is 6 digits, texted through AWS End User Messaging Notify (infrastructure/sms.tf). Each
//number has one PhoneCode at a time, made by the api and replaced by the next one it sends. Without
//NOTIFY_CONFIGURATION_ID, as when running locally, nothing is texted and the code comes back in the response
use std::collections::HashMap;

use aws_sdk_pinpointsmsvoicev2::{error::SdkError, operation::send_notify_text_message::SendNotifyTextMessageError};
use axum::{Json, extract::State, http::StatusCode};
use chrono::{DateTime, Utc};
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
    //A day's sends are counted from the first of them
    let mut rows = state.graph.execute(query("
        MERGE (c:PhoneCode {phone: $phone})
        WITH c, c.sentAt IS NOT NULL AND c.sentAt > datetime() - duration({seconds: $resendSeconds}) AS tooSoon,
             CASE WHEN c.dayStart IS NULL OR c.dayStart < datetime() - duration('P1D') THEN 0 ELSE c.sendsToday END AS sendsToday
        WITH c, tooSoon, sendsToday, NOT tooSoon AND sendsToday < $maxSends AS send
        CALL (c, send, sendsToday) {
            WITH * WHERE send
            SET c.code = $code, c.tries = 0, c.sentAt = datetime(),
                c.expiresAt = datetime() + duration({minutes: $minutes}),
                c.dayStart = CASE WHEN sendsToday = 0 THEN datetime() ELSE c.dayStart END,
                c.sendsToday = sendsToday + 1
        }
        RETURN tooSoon, send, c.expiresAt AS expiresAt
    ")
        .param("phone", phone.as_str())
        .param("code", code.as_str())
        .param("minutes", MINUTES_VALID)
        .param("resendSeconds", RESEND_SECONDS)
        .param("maxSends", MAX_SENDS_A_DAY)
    ).await.map_err(|e| internal(&e))?;
    let row = rows.next().await.map_err(|e| internal(&e))?.ok_or_else(|| internal(&"no row from send-code"))?;
    if row.get::<bool>("tooSoon").map_err(|e| internal(&e))? {
        return Err((StatusCode::TOO_MANY_REQUESTS, format!("A code is on its way. Give it {RESEND_SECONDS} seconds before asking for another.")));
    }
    if !row.get::<bool>("send").map_err(|e| internal(&e))? {
        return Err((StatusCode::TOO_MANY_REQUESTS, "That number has had all its codes for today. Try again tomorrow.".to_string()));
    }
    let expires_at = row.get::<DateTime<Utc>>("expiresAt").map_err(|e| internal(&e))?;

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

//whether the code is the one last sent to the phone, while it's still good. A wrong code counts against it. The
//PhoneCode is deleted once the account is made or the password reset, so one that fails for another reason can use it
//again
pub async fn check_code(state: &AppState, phone: &str, code: &str) -> Result<(), (StatusCode, String)> {
    let internal = |e: &dyn std::fmt::Display| {
        tracing::error!("{e}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
    };
    let mut rows = state.graph.execute(query("
        OPTIONAL MATCH (c:PhoneCode {phone: $phone})
        WITH c, c IS NOT NULL AND c.expiresAt > datetime() AS live, c.tries >= $maxTries AS spent
        WITH c, live, spent, live AND NOT spent AND c.code = $code AS right
        CALL (c, live, spent, right) { WITH * WHERE live AND NOT spent AND NOT right SET c.tries = c.tries + 1 }
        RETURN c IS NOT NULL AS sent, live, coalesce(spent, false) AS spent, right
    ")
        .param("phone", phone)
        .param("code", code.trim())
        .param("maxTries", MAX_TRIES)
    ).await.map_err(|e| internal(&e))?;
    let row = rows.next().await.map_err(|e| internal(&e))?.ok_or_else(|| internal(&"no row from check-code"))?;
    let get = |column: &str| row.get::<bool>(column).map_err(|e| internal(&e));
    let refused = |message: &str| Err((StatusCode::BAD_REQUEST, message.to_string()));
    if !get("sent")? {
        refused("Send a code to your phone first, then enter it here.")
    } else if !get("live")? {
        refused("That code has expired. Send a new one.")
    } else if get("spent")? {
        refused("That's too many wrong codes. Send a new one.")
    } else if !get("right")? {
        refused("That code doesn't match the one we texted. Check it and try again.")
    } else {
        Ok(())
    }
}
