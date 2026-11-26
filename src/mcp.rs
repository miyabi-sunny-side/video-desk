//! MCP tools over streamable HTTP at `/mcp`: holding the queue as `/api/hold` does, for an
//! agent that is about to use the GPU itself.
use crate::{
    desk::{Desk, Unheld},
    hold::{self, Refusal, Standing},
};
use axum::Router;
use rmcp::{
    ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{
        CallToolResult, ContentBlock as Content, Implementation, ServerCapabilities, ServerConfig,
    },
    schemars, tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
    },
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Status {
    /// Seconds to wait for the desk to be idle before answering (default 0, at most 600).
    pub wait_seconds: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hold {
    /// Who holds the queue: a name that tells your session or job apart, at most 40
    /// characters. Asking again with the same name renews your hold.
    pub by: String,
    /// What the GPU is needed for, at most 120 characters. It is shown on the page.
    pub reason: String,
    /// How many minutes the hold lasts before it runs out by itself: 1 to 240, 30 when left
    /// out. A hold without an end is for the page only.
    #[serde(default)]
    #[schemars(with = "u64", range(min = 1, max = 240))]
    pub minutes: hold::Minutes,
    /// Seconds to wait for the desk to be idle before answering (default 0, at most 600).
    pub wait_seconds: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Resume {
    /// The name you held the queue with: only your hold is lifted.
    pub by: String,
}

#[derive(Clone)]
struct Tools {
    desk: Arc<Desk>,
    tool_router: ToolRouter<Self>,
}

fn ok(standing: &Standing) -> CallToolResult {
    CallToolResult::success(vec![Content::text(
        serde_json::to_string_pretty(standing).unwrap_or_default(),
    )])
}

fn fail(unheld: &Unheld) -> CallToolResult {
    let why = match unheld {
        Unheld::Storage(message) => format!("the holds could not be kept: {message}"),
        Unheld::Refused(Refusal::ByEmpty) => {
            "say in `by` who holds the queue: the name of your session or job".to_owned()
        }
        Unheld::Refused(Refusal::ByTooLong) => {
            format!("`by` is at most {} characters", hold::BY_MAX)
        }
        Unheld::Refused(Refusal::ReasonEmpty) => "say in `reason` what for".to_owned(),
        Unheld::Refused(Refusal::ReasonTooLong) => {
            format!("`reason` is at most {} characters", hold::REASON_MAX)
        }
        Unheld::Refused(Refusal::Minutes) => format!(
            "`minutes` is a whole number from 1 to {}, {} when left out; to hold longer, ask \
             again before it runs out",
            hold::MOST_MINUTES,
            hold::DEFAULT_MINUTES
        ),
    };
    CallToolResult::error(vec![Content::text(format!(
        "refused: {why}. Nothing was changed."
    ))])
}

#[tool_router]
impl Tools {
    fn new(desk: Arc<Desk>) -> Self {
        Self {
            desk,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Where the queue of video-desk stands: whether anyone holds it (`held`, and `holds` with each `by`, `reason`, `since_unix` and `until_unix`, null for a hold until it is lifted), how many takes are being made (`making`) and wait their turn (`queued`), and whether the desk is `idle`: nothing is being made and it has given back the GPU it borrowed. With `wait_seconds`, answers once the desk is idle, or when the seconds have gone by. It counts takes only: what they are cannot be read."
    )]
    async fn queue_status(&self, Parameters(a): Parameters<Status>) -> CallToolResult {
        ok(&self
            .desk
            .standing_after(hold::wait(a.wait_seconds.unwrap_or(0)))
            .await)
    }

    #[tool(
        description = "Hold the queue of video-desk before your own job that uses the GPU, so that it begins no next video or still. The take being made now is made to its end, and then the desk gives the GPU back; orders are still taken. Call it with `wait_seconds` and start your job only once the answer says `idle: true`; when it says false, wait again with `queue_status` and `wait_seconds`. When your job takes longer, call `queue_hold` again with the same `by` before the hold runs out. When your job is done, always call `queue_resume`. A hold you forget runs out by itself after its minutes, and the user can resume the queue from the page at any time. Answers as `queue_status` does."
    )]
    async fn queue_hold(&self, Parameters(a): Parameters<Hold>) -> CallToolResult {
        let held = hold::ending(a.minutes)
            .map_err(Unheld::Refused)
            .and_then(|minutes| self.desk.hold(&a.by, &a.reason, &minutes));
        match held {
            Ok(_) => ok(&self
                .desk
                .standing_after(hold::wait(a.wait_seconds.unwrap_or(0)))
                .await),
            Err(e) => fail(&e),
        }
    }

    #[tool(
        description = "Lift your hold on the queue of video-desk once your job that used the GPU is done. Only the hold of `by` is lifted: the holds of others stay, and the queue goes on once none is left. Answers as `queue_status` does."
    )]
    async fn queue_resume(&self, Parameters(a): Parameters<Resume>) -> CallToolResult {
        match self.desk.resume(Some(&a.by)) {
            Ok(standing) => ok(&standing),
            Err(e) => fail(&e),
        }
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(
                "video-desk makes videos and stills on the shared GPU, one take after another. \
                 Before your own job that uses the GPU, `queue_hold` with `wait_seconds` and \
                 start only when the answer says `idle: true`; when the job is done, \
                 `queue_resume` with the same `by`.",
            )
    }
}

/// The endpoint keeps no sessions: each request is answered on its own, whatever session id it
/// carries. A session in memory would be gone once a release starts the desk anew, and a client
/// that does not open a new one could neither lift its hold nor see the queue.
pub fn endpoint<S: Clone + Send + Sync + 'static>(desk: &Arc<Desk>) -> Router<S> {
    let tools = Tools::new(desk.clone());
    let service = StreamableHttpService::new(
        move || Ok(tools.clone()),
        Arc::new(NeverSessionManager::default()),
        StreamableHttpServerConfig::default()
            .disable_allowed_hosts()
            .with_legacy_session_mode(false),
    );
    Router::new().nest_service("/mcp", service)
}
