//The Cognito user pool accounts live in (infrastructure/cognito.tf). The api makes each user with its phone verified
//by the api's own texted code, sets and resets its password, and signs it in and out. Every API checks the access
//tokens the pool issues with atlas_shared::auth
use std::fmt::Display;

use aws_sdk_cognitoidentityprovider::{
    Client,
    error::{DisplayErrorContext, ProvideErrorMetadata},
    types::{AttributeType, AuthFlowType, AuthenticationResultType, MessageActionType},
};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use atlas_shared::auth::expired;

#[derive(Clone)]
pub struct Cognito {
    client: Client,
    user_pool_id: String,
    client_id: String,
}

//a signed in session: the access token sent with every request, and the refresh token that gets the next one
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>, //only when signing in. Refreshing keeps the one they have
    pub expires_at: DateTime<Utc>,
}

type Refusal = (StatusCode, String);

fn internal(e: impl Display) -> Refusal {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
}

fn attribute(name: &str, value: &str) -> Result<AttributeType, Refusal> {
    AttributeType::builder().name(name).value(value).build().map_err(internal)
}

impl Cognito {
    //the pool's region is the start of its id, such as us-east-1 in us-east-1_AbC123
    pub async fn new(user_pool_id: String, client_id: String) -> Cognito {
        let region = user_pool_id.split('_').next().unwrap_or_default().to_string();
        let config = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(aws_config::Region::new(region.clone()))
            .load()
            .await;
        Cognito { client: Client::new(&config), user_pool_id, client_id }
    }

    //makes the user for a new account, with its phone verified and its password set, and gives back its username
    //and sub. A phone that already has a user is a 409
    pub async fn create_user(&self, phone: &str, email: &str, password: &str) -> Result<(String, String), Refusal> {
        let created = self.client.admin_create_user()
            .user_pool_id(&self.user_pool_id)
            .username(phone)
            .message_action(MessageActionType::Suppress)
            .user_attributes(attribute("phone_number", phone)?)
            .user_attributes(attribute("phone_number_verified", "true")?)
            .user_attributes(attribute("email", email)?)
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(s) if s.is_username_exists_exception() =>
                    (StatusCode::CONFLICT, "There's already an account with that phone number.".to_string()),
                _ => internal(DisplayErrorContext(e)),
            })?;
        let user = created.user().ok_or_else(|| internal("AdminCreateUser gave back no user"))?;
        let username = user.username().ok_or_else(|| internal("the new user has no username"))?.to_string();
        let sub = user.attributes().iter().find(|a| a.name() == "sub").and_then(|a| a.value())
            .ok_or_else(|| internal("the new user has no sub"))?.to_string();
        if let Err(e) = self.set_password(&username, password).await {
            self.delete_user(&username).await;
            return Err(e);
        }
        Ok((username, sub))
    }

    //removes a user, for an account that couldn't be finished. A failure is logged, and the user stays
    pub async fn delete_user(&self, username: &str) {
        if let Err(e) = self.client.admin_delete_user().user_pool_id(&self.user_pool_id).username(username).send().await {
            tracing::error!(username, "couldn't delete the cognito user: {}", DisplayErrorContext(e));
        }
    }

    //sets the password they sign in with. `username` is the user's, or its phone
    pub async fn set_password(&self, username: &str, password: &str) -> Result<(), Refusal> {
        self.client.admin_set_user_password()
            .user_pool_id(&self.user_pool_id)
            .username(username)
            .password(password)
            .permanent(true)
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(s) if s.is_invalid_password_exception() =>
                    (StatusCode::BAD_REQUEST, "Your password needs to be between 8 and 128 characters.".to_string()),
                _ => internal(DisplayErrorContext(e)),
            })?;
        Ok(())
    }

    //signs them out everywhere: every refresh token they have stops working, and access tokens run out within the hour
    pub async fn sign_out_everywhere(&self, phone: &str) -> Result<(), Refusal> {
        self.client.admin_user_global_sign_out().user_pool_id(&self.user_pool_id).username(phone).send().await
            .map_err(|e| internal(DisplayErrorContext(e)))?;
        Ok(())
    }

    pub async fn sign_in(&self, phone: &str, password: &str) -> Result<Tokens, Refusal> {
        let signed_in = self.client.admin_initiate_auth()
            .user_pool_id(&self.user_pool_id)
            .client_id(&self.client_id)
            .auth_flow(AuthFlowType::AdminUserPasswordAuth)
            .auth_parameters("USERNAME", phone)
            .auth_parameters("PASSWORD", password)
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(s) if s.is_not_authorized_exception() || s.is_user_not_found_exception() =>
                    (StatusCode::UNAUTHORIZED, "That phone number and password don't match an account.".to_string()),
                Some(s) if s.is_too_many_requests_exception() =>
                    (StatusCode::TOO_MANY_REQUESTS, "That's a lot of tries. Give it a few minutes and try again.".to_string()),
                _ => internal(DisplayErrorContext(e)),
            })?;
        tokens(signed_in.authentication_result(), signed_in.challenge_name().map(|c| c.as_str()))
    }

    //the next access token for a refresh token
    pub async fn refresh(&self, refresh_token: &str) -> Result<Tokens, Refusal> {
        let refreshed = self.client.admin_initiate_auth()
            .user_pool_id(&self.user_pool_id)
            .client_id(&self.client_id)
            .auth_flow(AuthFlowType::RefreshTokenAuth)
            .auth_parameters("REFRESH_TOKEN", refresh_token)
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(s) if s.is_not_authorized_exception() || s.is_user_not_found_exception() => expired(),
                _ => internal(DisplayErrorContext(e)),
            })?;
        tokens(refreshed.authentication_result(), refreshed.challenge_name().map(|c| c.as_str()))
    }

    //ends the session a refresh token belongs to. One that's already been revoked or has run out is fine
    pub async fn revoke(&self, refresh_token: &str) {
        let revoked = self.client.revoke_token().client_id(&self.client_id).token(refresh_token).send().await;
        if let Err(e) = revoked
            && e.code() != Some("UnsupportedTokenTypeException")
        {
            tracing::warn!("couldn't revoke a refresh token: {}", DisplayErrorContext(e));
        }
    }
}

fn tokens(result: Option<&AuthenticationResultType>, challenge: Option<&str>) -> Result<Tokens, Refusal> {
    let result = result.ok_or_else(|| internal(format!("cognito asked for a {challenge:?} challenge instead of signing in")))?;
    Ok(Tokens {
        access_token: result.access_token().ok_or_else(|| internal("cognito gave back no access token"))?.to_string(),
        refresh_token: result.refresh_token().map(str::to_string),
        expires_at: Utc::now() + chrono::Duration::seconds(result.expires_in().into()),
    })
}
