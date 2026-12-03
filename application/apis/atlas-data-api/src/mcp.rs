//The data API over MCP at /mcp: the same reference data and statistics as /v1, as tools. Streamable HTTP, stateless,
//with plain JSON responses. The key is checked before a request gets here (keys.rs), and each tool call is counted
use std::sync::Arc;

use axum::{Router, http::request::Parts};
use rmcp::{
    ErrorData, ServerHandler,
    handler::server::{tool::Extension, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{AppState, failure::Failure, keys, reference, stats};

pub fn router(state: AppState) -> Router<AppState> {
    let service = StreamableHttpService::new(
        move || Ok(Data { state: state.clone() }),
        Arc::new(NeverSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_sse_keep_alive(None)
            //Host is the function URL's behind CloudFront, and every call carries a key, so any host is fine
            .disable_allowed_hosts(),
    );
    Router::new().fallback_service(service)
}

#[derive(Clone)]
pub struct Data {
    state: AppState,
}

#[derive(Deserialize, JsonSchema)]
pub struct SearchArgs {
    /// What to search for, in a few words
    query: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct IdArgs {
    /// The id a search gave back
    id: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct TraitArgs {
    /// A Big Five facet, such as Assertiveness, Imagination or Orderliness
    name: String,
}

type Answer = Result<CallToolResult, ErrorData>;

impl Data {
    //counts the call for the organization that made it
    async fn count(&self, parts: &Parts, tool: &str) -> Result<(), ErrorData> {
        let caller = parts.extensions.get::<keys::Caller>()
            .ok_or_else(|| ErrorData::internal_error("the call reached a tool without a key", None))?;
        keys::count(&self.state, caller, tool).await;
        Ok(())
    }
}

//a read's answer as the tool's result. A refusal, such as an id that doesn't exist, is a tool error the agent can read
fn answer<T: Serialize>(result: Result<T, Failure>) -> Answer {
    Ok(match result.and_then(|body| serde_json::to_string(&body).map_err(crate::failure::internal)) {
        Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
        Err(Failure(_, message)) => CallToolResult::error(vec![ContentBlock::text(message)]),
    })
}

#[tool_router]
impl Data {
    #[tool(description = "Searches the Atlas's occupations (O*NET's, and ones people have added). Gives back each match's id, for get_occupation.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn search_occupations(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<SearchArgs>) -> Answer {
        self.count(&parts, "search_occupations").await?;
        answer(reference::search(&self.state, &reference::OCCUPATIONS, &args.query).await)
    }

    #[tool(description = "An occupation: the knowledge, skills, abilities and personality traits it takes, each with its importance, and its physical demands.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_occupation(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        self.count(&parts, "get_occupation").await?;
        answer(reference::occupation(&self.state, &args.id).await)
    }

    #[tool(description = "Searches the Atlas's skills. Gives back each match's id, for get_skill and the skill statistics.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn search_skills(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<SearchArgs>) -> Answer {
        self.count(&parts, "search_skills").await?;
        answer(reference::search(&self.state, &reference::SKILLS, &args.query).await)
    }

    #[tool(description = "A skill: its levels from Novice to Expert, and what each level needs in other skills, knowledge, abilities and traits.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_skill(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        self.count(&parts, "get_skill").await?;
        answer(reference::skill(&self.state, &args.id).await)
    }

    #[tool(description = "Searches the Atlas's topics of knowledge. Gives back each match's id, for get_topic and topic_levels.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn search_topics(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<SearchArgs>) -> Answer {
        self.count(&parts, "search_topics").await?;
        answer(reference::search(&self.state, &reference::TOPICS, &args.query).await)
    }

    #[tool(description = "A topic: its levels of understanding (Bloom's), the ideas in it, and its broader and narrower topics.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_topic(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        self.count(&parts, "get_topic").await?;
        answer(reference::topic(&self.state, &args.id).await)
    }

    #[tool(description = "Every ability the Atlas models (cognitive, physical, psychomotor and sensory), with its id.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn list_abilities(&self, Extension(parts): Extension<Parts>) -> Answer {
        self.count(&parts, "list_abilities").await?;
        answer(reference::abilities(&self.state, None).await)
    }

    #[tool(description = "An ability, with examples of it at rising levels.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn get_ability(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        self.count(&parts, "get_ability").await?;
        answer(reference::abilities(&self.state, Some(&args.id)).await
            .and_then(|found| found.into_iter().next().ok_or_else(|| Failure::not_found("ability"))))
    }

    #[tool(description = "Searches organizations by name. Lists those with a verified account or with enough people who've worked there for statistics. Gives back each one's id, for organization_skills.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn search_organizations(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<SearchArgs>) -> Answer {
        self.count(&parts, "search_organizations").await?;
        answer(reference::organizations(&self.state, &args.query).await)
    }

    #[tool(description = "How many people have an account in the Atlas, rounded.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn population(&self, Extension(parts): Extension<Parts>) -> Answer {
        self.count(&parts, "population").await?;
        answer(stats::population_of(&self.state).await)
    }

    #[tool(description = "How many people are at each level of a skill, from Novice to Expert. Counts are rounded to the nearest 5, and a group under the minimum is null.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn skill_levels(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        self.count(&parts, "skill_levels").await?;
        answer(stats::skill_levels_of(&self.state, &args.id).await)
    }

    #[tool(description = "The skills most often held by people who have a skill, with how many hold each. Counts are rounded, and small groups are held back.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn skills_held_with(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        self.count(&parts, "skills_held_with").await?;
        answer(stats::skills_held_with_of(&self.state, &args.id).await)
    }

    #[tool(description = "How many people are at each level of understanding of a topic, from Remember to Create. Counts are rounded, and small groups are held back.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn topic_levels(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        self.count(&parts, "topic_levels").await?;
        answer(stats::topic_levels_of(&self.state, &args.id).await)
    }

    #[tool(description = "How people's scores on a Big Five facet spread from 0 to 1, in tenths. Counts are rounded, and small groups are held back.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn trait_spread(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<TraitArgs>) -> Answer {
        self.count(&parts, "trait_spread").await?;
        answer(stats::trait_spread_of(&self.state, &args.name).await)
    }

    #[tool(description = "How people's measured levels of an ability spread from 0 to 1, in tenths. Counts are rounded, and small groups are held back.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn ability_spread(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        self.count(&parts, "ability_spread").await?;
        answer(stats::ability_spread_of(&self.state, &args.id).await)
    }

    #[tool(description = "The skills most often held by people who've worked at an organization, with how many hold each. Counts are rounded, and small groups are held back.",
        annotations(read_only_hint = true, open_world_hint = false))]
    async fn organization_skills(&self, Extension(parts): Extension<Parts>, Parameters(args): Parameters<IdArgs>) -> Answer {
        self.count(&parts, "organization_skills").await?;
        answer(stats::organization_skills_of(&self.state, &args.id).await)
    }
}

#[tool_handler]
impl ServerHandler for Data {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(ServerCapabilities::builder().enable_tools().build());
        info.server_info = Implementation::new("atlas-of-us-data", env!("CARGO_PKG_VERSION"));
        info.instructions = Some("The Atlas of Us data API: the Atlas's reference data on occupations, skills, topics, \
            abilities and organizations, and statistics over the people in the Atlas. Statistics are counts rounded to \
            the nearest 5, and a group too small to count is null. Search first to get an id.".to_string());
        info
    }
}
