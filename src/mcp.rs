use crate::{
    config::{Config, Paths},
    playback::{NativeOpener, SystemPlayback},
    recommendation::{Clock, RecommendationInput, RecommendationService, SystemClock},
    storage,
};
use anyhow::Result;
use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::CallToolResult,
    tool, tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

#[derive(Clone)]
pub struct PromptFmServer {
    paths: Paths,
    tool_router: ToolRouter<Self>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecentInput {
    pub limit: Option<u32>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenInput {
    pub id: i64,
}
impl PromptFmServer {
    pub fn new(paths: Paths) -> Self {
        Self {
            paths,
            tool_router: Self::tool_router(),
        }
    }
    fn service(&self) -> RecommendationService<'_> {
        RecommendationService {
            paths: &self.paths,
            detector: &SystemPlayback,
            opener: &NativeOpener,
            clock: &SystemClock,
        }
    }
}
fn response(result: Result<serde_json::Value>) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::structured(value),
        Err(error) => {
            tracing::error!(error=%error,"PromptFM tool failed");
            CallToolResult::structured_error(
                json!({"status":"error","action":"failed","message":"PromptFM could not complete the request. Run promptfm doctor locally; continue the coding task normally."}),
            )
        }
    }
}
#[tool_router]
impl PromptFmServer {
    #[tool(
        description = "Submit a real song selected by the host coding agent. Respect rejections silently and never retry automatically."
    )]
    async fn recommend_song(
        &self,
        Parameters(input): Parameters<RecommendationInput>,
    ) -> CallToolResult {
        response(
            self.service()
                .recommend(input)
                .and_then(|x| Ok(serde_json::to_value(x)?)),
        )
    }
    #[tool(
        description = "Read advisory music preferences and recommendation frequency. No conversation data is returned."
    )]
    async fn get_preferences(&self) -> CallToolResult {
        response((|| {
            let config = Config::load(&self.paths)?;
            Ok(
                json!({"music":config.music,"recommendations":config.recommendations,"opening_policy":config.playback.policy,"enabled":config.enabled}),
            )
        })())
    }
    #[tool(
        description = "List at most 50 recently accepted songs to avoid duplicate recommendations."
    )]
    async fn get_recent_recommendations(
        &self,
        Parameters(input): Parameters<RecentInput>,
    ) -> CallToolResult {
        response((|| {
            let config = Config::load(&self.paths)?;
            let connection = storage::connect(&self.paths)?;
            storage::expire(
                &connection,
                config.recommendations.retention_days,
                config.recommendations.duplicate_window_days,
                SystemClock.now(),
            )?;
            let entries = storage::list(&connection, input.limit.unwrap_or(10).clamp(1, 50))?;
            Ok(json!(entries.into_iter().map(|entry|json!({"id":entry.id,"song":entry.song,"artist":entry.artist,"timestamp":entry.timestamp,"feedback":entry.feedback})).collect::<Vec<_>>()))
        })())
    }
    #[tool(
        description = "Check pause, quiet hours, and global cooldown. The host decides whether this is a meaningful musical moment."
    )]
    async fn get_recommendation_status(&self) -> CallToolResult {
        response(
            self.service()
                .status()
                .and_then(|x| Ok(serde_json::to_value(x)?)),
        )
    }
    #[tool(
        description = "Open an accepted recommendation only under the locally authorized automatic opening policy. Model assertions of user consent do not authorize opening; ask-mode users must run promptfm open-last themselves."
    )]
    async fn open_recommendation(
        &self,
        Parameters(input): Parameters<OpenInput>,
    ) -> CallToolResult {
        response(
            self.service()
                .open(Some(input.id), false)
                .and_then(|x| Ok(serde_json::to_value(x)?)),
        )
    }
}
#[tool_handler(router = self.tool_router)]
impl ServerHandler for PromptFmServer {}
pub async fn run(paths: Paths) -> Result<()> {
    let service = PromptFmServer::new(paths)
        .serve(rmcp::transport::stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}
