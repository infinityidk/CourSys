//! The desktop cookie and the MCP grant have disjoint capabilities. An agent
//! never receives the desktop cookie, CAS credentials or an enrollment route.
mod batch;
mod cache;
mod catalog;
mod config;
mod planner;
mod reviews;
mod syllabus;
pub(crate) use reviews::Inspection;
#[cfg(test)]
mod tests;
mod tools;

use crate::{
    api::{error::AppError, extractor::AuthSession},
    reviews::{Event, Mode},
    state::{AppState, Session},
};
use axum::{
    Json,
    extract::{Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use config::{Registration, Settings};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tower::ServiceExt;
use uuid::Uuid;

pub struct Desktop {
    settings: Settings,
    send: Arc<dyn Fn(Event) -> bool + Send + Sync>,
}

impl Desktop {
    pub fn new(
        port: u16,
        send: impl Fn(Event) -> bool + Send + Sync + 'static,
    ) -> Option<Arc<Self>> {
        Some(Arc::new(Self {
            settings: Settings::discover(port)?,
            send: Arc::new(send),
        }))
    }
}

struct Grant {
    key: String,
    registration: Registration,
    workspace: Arc<tools::Workspace>,
}

impl Drop for Grant {
    fn drop(&mut self) {
        self.workspace.stop.cancel();
    }
}

#[derive(Default)]
struct Access {
    grant: Option<Grant>,
    mode: Mode,
    error: Option<String>,
}

pub struct Agent {
    desktop: Option<Arc<Desktop>>,
    access: Mutex<Access>,
}

#[derive(Serialize, ts_rs::TS)]
#[ts(
    export,
    rename = "AgentStatus",
    export_to = "../../frontend/src/bindings/AgentStatus.ts"
)]
pub struct Status {
    enabled: bool,
    mode: Mode,
    error: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Toggle {
    enabled: bool,
    mode: Mode,
}

impl Access {
    fn status(&self) -> Status {
        Status {
            enabled: self.grant.is_some(),
            mode: self.mode,
            error: self.error.clone(),
        }
    }

    fn apply(
        &mut self,
        desktop: &Arc<Desktop>,
        Toggle { enabled, mode }: Toggle,
    ) -> anyhow::Result<()> {
        self.mode = mode;
        if !enabled {
            if let Some(mut grant) = self.grant.take() {
                grant.workspace.stop.cancel();
                grant.registration.remove()?;
            }
            return Ok(());
        }
        if let Some(grant) = &mut self.grant {
            if grant.workspace.mode != mode {
                grant.workspace.stop.cancel();
                grant.workspace = Arc::new(tools::Workspace::new(desktop.clone(), mode));
            }
        } else {
            let key = Uuid::new_v4().to_string();
            self.grant = Some(Grant {
                registration: desktop.settings.register(&key)?,
                key,
                workspace: Arc::new(tools::Workspace::new(desktop.clone(), mode)),
            });
        }
        Ok(())
    }
}

impl Agent {
    pub fn new(desktop: Option<Arc<Desktop>>, account: &str) -> Self {
        let mut access = Access::default();
        if let Some(ctx) = &desktop {
            let result = ctx
                .settings
                .saved(account)
                .and_then(|pref| access.apply(ctx, pref));
            if let Err(error) = result {
                access.error = Some(error.to_string());
            }
        }
        Self {
            desktop,
            access: Mutex::new(access),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Access> {
        self.access
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn close(&self) {
        self.lock().grant.take();
    }

    fn update(&self, session: &Session, input: Toggle) -> Result<Status, AppError> {
        let Some(ctx) = &self.desktop else {
            return Err(AppError::bad_request("无法定位本机 Codex 配置目录"));
        };
        let mut access = self.lock();
        if session.tis.is_expired() {
            return Err(AppError::expired());
        }
        let mut result = access.apply(ctx, input);
        // A disabled preference must survive even if another program has
        // edited the registration and we cannot safely remove it.
        if result.is_ok() || !input.enabled {
            result = ctx.settings.save(&session.account, input).and(result);
        }
        if result.is_err() {
            access.grant.take();
        }
        access.error = result.err().map(|err| err.to_string());
        Ok(access.status())
    }
}

pub async fn status(AuthSession(session): AuthSession) -> Json<Status> {
    Json(session.agent.lock().status())
}

pub async fn toggle(
    AuthSession(session): AuthSession,
    Json(input): Json<Toggle>,
) -> Result<Json<Status>, AppError> {
    tokio::task::spawn_blocking(move || session.agent.update(&session, input))
        .await?
        .map(Json)
}

// Streamable HTTP in stateless JSON mode. Authenticate *each* request, including
// discovery. Only the GUI /api namespace accepts the desktop session cookie.
pub async fn serve(State(state): State<AppState>, request: Request) -> Response {
    let headers = request.headers();
    let Some(session) = state.current_session() else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let Some(ctx) = &session.agent.desktop else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let host = format!("127.0.0.1:{}", ctx.settings.port);
    if headers.get(header::HOST).is_none_or(|h| h != host.as_str())
        || headers.contains_key(header::ORIGIN)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(workspace) = session
        .agent
        .lock()
        .grant
        .as_ref()
        .filter(|g| {
            headers
                .get(config::HEADER)
                .is_some_and(|v| v == g.key.as_str())
        })
        .map(|g| g.workspace.clone())
    else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let stop = workspace.stop.clone();
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_cancellation_token(stop.child_token());
    let server = tools::Server::new(session.clone(), workspace);
    let service: StreamableHttpService<_, LocalSessionManager> =
        StreamableHttpService::new(move || Ok(server.clone()), Default::default(), config);
    tokio::select! {
        biased;
        _ = stop.cancelled() => StatusCode::FORBIDDEN.into_response(),
        response = tokio::time::timeout(Duration::from_secs(55), service.oneshot(request)) => {
            if session.tis.is_expired() {
                state.sign_out(&session.token);
                return StatusCode::FORBIDDEN.into_response();
            }
            if stop.is_cancelled() {
                return StatusCode::FORBIDDEN.into_response();
            }
            match response {
                Ok(Ok(response)) => response.map(axum::body::Body::new),
                Err(_) => StatusCode::GATEWAY_TIMEOUT.into_response(),
            }
        }
    }
}
