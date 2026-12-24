#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod agent;
mod api;
#[cfg(target_os = "linux")]
mod desktop;
mod icon;
mod models;
mod nces;
mod reviews;
mod services;
mod state;
mod utils;
use crate::state::AppState;
use axum::response::IntoResponse;
use rust_embed::RustEmbed;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

#[derive(RustEmbed)]
#[folder = "../frontend/dist"]
struct Assets;

async fn serve_frontend(uri: axum::http::Uri) -> axum::response::Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };

    if let Some(file) = Assets::get(path) {
        return axum::response::Response::builder()
            .header(
                "Content-Type",
                mime_guess::from_path(path).first_or_octet_stream().as_ref(),
            )
            .body(axum::body::Body::from(file.data))
            .unwrap();
    }

    let file = Assets::get("index.html").expect("index.html not embedded");
    axum::response::Response::builder()
        .header("Content-Type", "text/html")
        .body(axum::body::Body::from(file.data))
        .unwrap()
}

fn is_api_path(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

async fn serve_fallback(uri: axum::http::Uri) -> axum::response::Response {
    if is_api_path(uri.path()) {
        return axum::http::StatusCode::NOT_FOUND.into_response();
    }
    serve_frontend(uri).await
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    #[cfg(target_os = "linux")]
    {
        if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--install-desktop"))
        {
            return match desktop::install() {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("无法添加 CourSys 到应用菜单，{err}");
                    std::process::ExitCode::FAILURE
                }
            };
        }
        desktop::init();
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut event_loop = EventLoopBuilder::<reviews::Event>::with_user_event().build();
    let agent_events = event_loop.create_proxy();
    let state = AppState::new(agent::Desktop::new(port, move |event| {
        agent_events.send_event(event).is_ok()
    }));
    let app = api::router::create_router(state.clone()).fallback(serve_fallback);

    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    // A GTK screen can report -1 for unknown DPI, which WebKit treats as a negative zoom.
    #[cfg(target_os = "linux")]
    if let Some(screen) = gtk::gdk::Screen::default()
        && screen.resolution() <= 0.0
    {
        screen.set_resolution(96.0);
    }
    #[cfg(target_os = "linux")]
    desktop::title_icon();
    let window = WindowBuilder::new()
        .with_title("CourSys")
        .with_inner_size(tao::dpi::LogicalSize::new(1200.0, 800.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(820.0, 590.0))
        .build(&event_loop)
        .unwrap();

    icon::apply(&window);
    let proxy = event_loop.create_proxy();
    let reset = proxy.clone();
    let host = format!("127.0.0.1:{port}");
    let origin = format!("http://{host}");
    let builder = WebViewBuilder::new()
        .with_url(&origin)
        .with_ipc_handler(move |request| {
            if request.uri().scheme_str() == Some("http")
                && request
                    .uri()
                    .authority()
                    .is_some_and(|a| a.as_str() == host)
                && let Ok(event) = serde_json::from_str(request.body())
            {
                let _ = proxy.send_event(event);
            }
        })
        .with_on_page_load_handler(move |stage, _| {
            if matches!(stage, wry::PageLoadEvent::Started) {
                let _ = reset.send_event(reviews::Event::Reset);
            }
        })
        .with_navigation_handler(move |url| {
            url == "about:srcdoc"
                || url == "about:blank"
                || url
                    .strip_prefix(&origin)
                    .is_some_and(|s| s.starts_with('/'))
        })
        .with_new_window_req_handler(|url, _| {
            if matches!(
                url.as_str(),
                "https://tis.sustech.edu.cn/"
                    | "https://github.com/infinityidk/CourSys/releases/latest"
            ) && let Err(error) = webbrowser::open(&url)
            {
                tracing::warn!("Failed to open browser: {error}");
            }
            wry::NewWindowResponse::Deny
        });
    let mut browser = reviews::Browser::mount(&window, builder, event_loop.create_proxy()).unwrap();
    let notify = event_loop.create_proxy();
    let mut campus = std::sync::Weak::<state::Session>::new();

    // Return to main so WebView, the window and the runtime drop in order on close.
    let status = event_loop.run_return(|event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            tao::event::Event::UserEvent(reviews::Event::School { id, login })
                if browser.accepts_school_login(id) =>
            {
                let user = campus.upgrade();
                let notify = notify.clone();
                tokio::spawn(async move {
                    let redirect = match user {
                        Some(user) => user.tis.nces_redirect(&login).await,
                        None => None,
                    };
                    tracing::debug!(automatic = redirect.is_some(), "NCES school sign-in");
                    let _ = notify.send_event(reviews::Event::Navigate {
                        id,
                        url: redirect.unwrap_or(login).into(),
                    });
                });
            }
            tao::event::Event::UserEvent(command) => {
                match command {
                    reviews::Event::Connect
                    | reviews::Event::Open {
                        mode: reviews::Mode::Campus,
                        ..
                    } => campus = state.campus_login(),
                    reviews::Event::Close | reviews::Event::Reset => {
                        campus = std::sync::Weak::new()
                    }
                    _ => {}
                }
                browser.handle(&window, command)
            }
            tao::event::Event::WindowEvent {
                event: tao::event::WindowEvent::CloseRequested,
                ..
            } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
    state.shutdown();
    std::process::ExitCode::from(status as u8)
}

#[cfg(test)]
mod tests {
    use super::serve_fallback;
    use axum::http::{StatusCode, Uri};

    #[test]
    fn release_versions_match() {
        let frontend: serde_json::Value =
            serde_json::from_str(include_str!("../../frontend/package.json")).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../.release-please-manifest.json")).unwrap();
        assert_eq!(frontend["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(manifest["."], env!("CARGO_PKG_VERSION"));
    }

    #[tokio::test]
    async fn unknown_api_paths_do_not_fall_back_to_the_spa() {
        let response = serve_fallback(Uri::from_static("/api/missing")).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
