//The MCP server at /mcp, for a person's own agents (documentation/architecture/mcp.md). It speaks Streamable HTTP,
//stateless and with plain JSON responses, so each call is one request and one answer, which suits Lambda.
//
//Agent access comes with the subscription, checked on every call, so a key stops working when it lapses.
//A caller presents an API key or a Cognito access token in x-atlas-token: CloudFront's /mcp behavior moves the
//agent's `Authorization: Bearer` there, since CloudFront signs its requests to the api in Authorization. Running
//locally, the bearer is read from Authorization itself. Every tool reads, and calls the handler behind the app's
//matching GET route, so agents see exactly what the app shows
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, StatusCode, header, request::Parts},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use rmcp::{
    ErrorData, ServerHandler,
    handler::server::{tool::Extension, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    operations::{auth::{AuthUser, TOKEN_HEADER}, keys as api_keys},
    abilities, characteristics, occupations, people, personality, skills, social, topics,
    state::AppState,
};

//how the caller proved who they are, recorded on every call
#[derive(Clone, Debug)]
pub enum Via {
    ApiKey { key_id: String },
    Session, //a Cognito access token, as the app and the OAuth connectors send
}

//who's calling /mcp, found by `authenticate` before the MCP service sees the request
#[derive(Clone, Debug)]
pub struct Caller {
    pub person_id: String,
    pub via: Via,
}

pub fn router(state: AppState) -> Router<AppState> {
    let tools_state = state.clone();
    let service = StreamableHttpService::new(
        move || Ok(Atlas::new(tools_state.clone())),
        Arc::new(NeverSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_sse_keep_alive(None)
            //Host is the function URL's behind CloudFront, and every call carries a credential, so any host is fine
            .disable_allowed_hosts(),
    );
    Router::new()
        .fallback_service(service)
        .layer(middleware::from_fn_with_state(state, authenticate))
}

//401 with the header MCP clients look for, so they know to send a credential
fn refuse(message: String) -> Response {
    let mut response = (StatusCode::UNAUTHORIZED, message).into_response();
    response.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    response
}

//finds who's calling from their API key or Cognito access token, and turns away anyone without one
async fn authenticate(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    let headers = request.headers();
    let credential = headers.get(TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .or_else(|| headers.get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::to_string));
    let Some(credential) = credential.map(|c| c.trim().to_string()).filter(|c| !c.is_empty()) else {
        return refuse("Send an Atlas API key as a bearer token. Make one on the Credits page.".to_string());
    };

    let caller = if credential.starts_with(api_keys::KEY_PREFIX) {
        api_keys::person_for_key(&state, &credential).await
            .map(|(person_id, key_id)| Caller { person_id, via: Via::ApiKey { key_id } })
    } else {
        match state.auth.verify(&credential).await {
            Ok(sub) => state.auth.person_id(&sub).await
                .map(|person_id| Caller { person_id, via: Via::Session }),
            Err(refusal) => Err(refusal),
        }
    };
    let caller = match caller {
        Ok(caller) => match crate::operations::credits::subscribed(&state, &caller.person_id).await {
            Ok(true) => Ok(caller),
            Ok(false) => Err((StatusCode::PAYMENT_REQUIRED, crate::operations::credits::AGENTS_NEED_SUBSCRIPTION.to_string())),
            Err(refusal) => Err(refusal),
        },
        Err(refusal) => Err(refusal),
    };
    match caller {
        Ok(caller) => {
            request.extensions_mut().insert(caller);
            next.run(request).await
        }
        Err((StatusCode::UNAUTHORIZED, message)) => refuse(message),
        Err(refusal) => refusal.into_response(),
    }
}

#[derive(Clone)]
pub struct Atlas {
    state: AppState,
}

#[derive(Deserialize, JsonSchema)]
pub struct SearchArgs {
    /// What to search for, in a few words
    query: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct IdArgs {
    /// The id a search or another tool gave back
    id: String,
}

type Answer = Result<CallToolResult, ErrorData>;
type HandlerResult<T> = Result<Json<T>, (StatusCode, String)>;

//the caller `authenticate` found, logged with the tool for metering
fn caller(parts: &Parts, tool: &str) -> Result<String, ErrorData> {
    let caller = parts.extensions.get::<Caller>()
        .ok_or_else(|| ErrorData::internal_error("the call reached a tool without a caller", None))?;
    let (via, key_id) = match &caller.via {
        Via::ApiKey { key_id } => ("api_key", Some(key_id.as_str())),
        Via::Session => ("session", None),
    };
    tracing::info!(tool, person_id = caller.person_id, via, key_id, "mcp tool call");
    Ok(caller.person_id.clone())
}

fn as_user(person_id: &str) -> AuthUser {
    AuthUser { person_id: person_id.to_string() }
}

//a handler's answer as the tool's result. A refusal, such as an id that doesn't exist, is a tool error the agent
//can read and act on
fn value<T: Serialize>(result: HandlerResult<T>) -> Result<Value, CallToolResult> {
    match result {
        Ok(Json(body)) => serde_json::to_value(body)
            .map_err(|e| CallToolResult::error(vec![ContentBlock::text(format!("Couldn't read the answer: {e}"))])),
        Err((_, message)) => Err(CallToolResult::error(vec![ContentBlock::text(message)])),
    }
}

fn answer(result: Result<Value, CallToolResult>) -> Answer {
    Ok(match result {
        Ok(body) => CallToolResult::success(vec![ContentBlock::text(body.to_string())]),
        Err(error) => error,
    })
}

//several reads as one object, named by what each is. The first refusal is the answer
macro_rules! combine {
    ($($name:literal => $read:expr),+ $(,)?) => {
        async { Ok::<Value, CallToolResult>(json!({ $($name: value($read.await)?),+ })) }.await
    };
}

#[tool_router]
impl Atlas {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    fn state(&self) -> State<AppState> {
        State(self.state.clone())
    }

    #[tool(description = "Who the person is: their name, username, contact details and their settings in the Atlas.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_me(&self, Extension(parts): Extension<Parts>) -> Answer {
        let user = as_user(&caller(&parts, "get_me")?);
        answer(value(crate::operations::auth::me(self.state(), user).await))
    }

    #[tool(description = "The person's Big Five personality: each trait and facet they've been scored on, and how far through the personality scenarios they are.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_personality(&self, Extension(parts): Extension<Parts>) -> Answer {
        let id = caller(&parts, "get_personality")?;
        answer(combine! {
            "scoring" => personality::profile::scenarios::get_scoring(self.state(), as_user(&id)),
            "progress" => personality::profile::scenarios::get_user_scenario_progress(self.state(), as_user(&id)),
        })
    }

    #[tool(description = "The person's written personality report, as it stands. It's written in the Atlas once they've finished every scenario.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_personality_report(&self, Extension(parts): Extension<Parts>) -> Answer {
        let user = as_user(&caller(&parts, "get_personality_report")?);
        answer(value(personality::profile::report::get_report(self.state(), user).await))
    }

    #[tool(description = "The person's abilities (physical, sensory, cognitive and more) with their levels, and what they've told the Atlas about their body: measurements, impairments and conditions.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_abilities(&self, Extension(parts): Extension<Parts>) -> Answer {
        let user = as_user(&caller(&parts, "get_abilities")?);
        answer(value(abilities::profile::standing::abilities(self.state(), user).await))
    }

    #[tool(description = "The person's characteristics, facts about them that are one of a few choices, such as their sex, which hand they use, their eye color and their blood type, with their answer to each.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_characteristics(&self, Extension(parts): Extension<Parts>) -> Answer {
        let user = as_user(&caller(&parts, "get_characteristics")?);
        answer(value(characteristics::profile::get_characteristics(self.state(), user).await))
    }

    #[tool(description = "The person's written abilities summary, as it stands.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_abilities_summary(&self, Extension(parts): Extension<Parts>) -> Answer {
        let user = as_user(&caller(&parts, "get_abilities_summary")?);
        answer(value(abilities::profile::summary::get_summary(self.state(), user).await))
    }

    #[tool(description = "The person's skills: the level they've reached in each, the levels they're aiming for, what they practice, and the timeline of when they reached each level.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_skills(&self, Extension(parts): Extension<Parts>) -> Answer {
        let id = caller(&parts, "get_skills")?;
        answer(combine! {
            "achievements" => skills::profile::achievement::list_achievements(self.state(), as_user(&id)),
            "goals" => skills::profile::goals::goals(self.state(), as_user(&id)),
            "practice" => skills::profile::practice::practice(self.state(), as_user(&id)),
            "timeline" => skills::profile::timeline::timeline(self.state(), as_user(&id)),
        })
    }

    #[tool(description = "Skills the Atlas suggests the person adds, and the next step up in the skills they have.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_skill_suggestions(&self, Extension(parts): Extension<Parts>) -> Answer {
        let id = caller(&parts, "get_skill_suggestions")?;
        answer(combine! {
            "suggestions" => skills::profile::achievement::suggestions(self.state(), as_user(&id)),
            "next_steps" => skills::profile::achievement::next_steps(self.state(), as_user(&id)),
        })
    }

    #[tool(description = "The topics the person knows, is curious about or avoids, with how well they know each one.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_topics(&self, Extension(parts): Extension<Parts>) -> Answer {
        let user = as_user(&caller(&parts, "get_topics")?);
        answer(value(topics::profile::list_engagements(self.state(), user).await))
    }

    #[tool(description = "The person's overall summary of who they are, across every part of the Atlas, as it stands.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_overall(&self, Extension(parts): Extension<Parts>) -> Answer {
        let user = as_user(&caller(&parts, "get_overall")?);
        answer(value(people::overall::get_summary(self.state(), user).await))
    }

    #[tool(description = "The person's social network: the people they know and how, and where they've worked.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_network(&self, Extension(parts): Extension<Parts>) -> Answer {
        let user = as_user(&caller(&parts, "get_network")?);
        answer(value(social::people::get_network(self.state(), user).await))
    }

    #[tool(description = "The occupations closest to the person's skills, knowledge and abilities, and what each would take.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn closest_occupations(&self, Extension(parts): Extension<Parts>) -> Answer {
        let user = as_user(&caller(&parts, "closest_occupations")?);
        answer(value(occupations::profile::closest(self.state(), user).await))
    }

    #[tool(description = "Searches the Atlas's skills. Gives back each match's id, for get_skill.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn search_skills(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<SearchArgs>) -> Answer {
        caller(&parts, "search_skills")?;
        answer(value(skills::atlas::search(self.state(), Query(skills::atlas::SearchParams { q: args.query })).await))
    }

    #[tool(description = "A skill in the Atlas: what it is, its levels and what each takes.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_skill(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        caller(&parts, "get_skill")?;
        answer(value(skills::atlas::get_skill(self.state(), Path(args.id)).await))
    }

    #[tool(description = "Searches the Atlas's topics. Gives back each match's id, for get_topic.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn search_topics(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<SearchArgs>) -> Answer {
        caller(&parts, "search_topics")?;
        answer(value(topics::atlas::search(self.state(), Query(topics::atlas::SearchParams { q: args.query })).await))
    }

    #[tool(description = "A topic in the Atlas: what it covers and the ideas in it.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_topic(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        caller(&parts, "get_topic")?;
        answer(value(topics::atlas::get_topic(self.state(), Path(args.id)).await))
    }

    #[tool(description = "Searches the Atlas's occupations. Gives back each match's id, for get_occupation.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn search_occupations(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<SearchArgs>) -> Answer {
        caller(&parts, "search_occupations")?;
        answer(value(occupations::atlas::search(self.state(), Query(occupations::atlas::SearchParams { q: args.query })).await))
    }

    #[tool(description = "An occupation in the Atlas: what the work takes in skills, knowledge and abilities, and how the person measures up to it.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_occupation(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        let user = as_user(&caller(&parts, "get_occupation")?);
        answer(value(occupations::atlas::get_occupation(self.state(), Some(user), Path(args.id)).await))
    }
}

#[tool_handler]
impl ServerHandler for Atlas {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(ServerCapabilities::builder().enable_tools().build());
        info.server_info = Implementation::new("atlas-of-us", env!("CARGO_PKG_VERSION"));
        info.instructions = Some("The Atlas of Us maps who a person is (their personality, skills, knowledge, abilities, \
            characteristics and social network) and who they could become. These tools read the Atlas of the person whose key this is, \
            and the Atlas's reference data on skills, topics and occupations. Everything is read-only.".to_string());
        info
    }
}
