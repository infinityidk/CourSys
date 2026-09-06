#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod api;
mod models;
mod services;
mod state;
mod utils;
use crate::state::AppState;
use axum::response::IntoResponse;
use rust_embed::RustEmbed;
use std::{net::IpAddr, time::Instant};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

#[cfg(target_os = "linux")]
use tao::platform::unix::WindowExtUnix;
#[cfg(target_os = "linux")]
use wry::WebViewBuilderExtUnix;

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

fn is_expected_local_syllabus_url(url: &reqwest::Url, port: u16) -> bool {
    let Some(course_id) = url.path().strip_prefix("/api/syllabus/") else {
        return false;
    };
    url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.port() == Some(port)
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && !course_id.is_empty()
        && !course_id.contains('/')
}

fn targets_loopback(url: &reqwest::Url) -> bool {
    url.host_str() == Some("localhost")
        || url
            .host_str()
            .and_then(|host| host.parse::<IpAddr>().ok())
            .is_some_and(|address| address.is_loopback())
}

#[tokio::main]
async fn main() {
    // Initialize logging
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let state = AppState::new();

    let session_store = state.session_store.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_mins(10));
        loop {
            interval.tick().await;
            let now = Instant::now();
            session_store.retain(|_, (expire_at, _)| *expire_at > now);
        }
    });

    let state_for_wry = state.clone();

    // Create router
    let app = api::router::create_router(state).fallback(serve_fallback);

    // Start server
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std_listener.set_nonblocking(true).unwrap();
    let listener = tokio::net::TcpListener::from_std(std_listener).unwrap();
    let port = listener.local_addr().unwrap().port();

    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("CourSys")
        .with_inner_size(tao::dpi::LogicalSize::new(1200.0, 800.0))
        .build(&event_loop)
        .unwrap();

    let builder = WebViewBuilder::new()
        .with_url(format!("http://127.0.0.1:{port}"))
        .with_new_window_req_handler(move |url, _features| {
            let Ok(mut parsed_url) = reqwest::Url::parse(&url) else {
                tracing::warn!("Rejected malformed new-window URL");
                return wry::NewWindowResponse::Deny;
            };
            if !matches!(parsed_url.scheme(), "http" | "https") {
                tracing::warn!(
                    scheme = parsed_url.scheme(),
                    "Rejected new-window URL scheme"
                );
                return wry::NewWindowResponse::Deny;
            }

            let is_local_syllabus = is_expected_local_syllabus_url(&parsed_url, port);
            if targets_loopback(&parsed_url) && !is_local_syllabus {
                tracing::warn!("Rejected unexpected loopback new-window URL");
                return wry::NewWindowResponse::Deny;
            }
            if is_local_syllabus
                && let Some(syllabus_token) = state_for_wry
                    .session_store
                    .iter()
                    .find(|entry| entry.value().0 > Instant::now())
                    .map(|entry| entry.value().1.syllabus_token.clone())
            {
                parsed_url
                    .query_pairs_mut()
                    .append_pair("syllabus_token", &syllabus_token);
            }

            if let Err(error) = webbrowser::open(parsed_url.as_str()) {
                tracing::warn!("Failed to open browser: {}", error);
            }
            wry::NewWindowResponse::Deny
        });

    #[cfg(not(target_os = "linux"))]
    let _webview = builder.build(&window).unwrap();

    #[cfg(target_os = "linux")]
    let _webview = builder.build_gtk(window.default_vbox().unwrap()).unwrap();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let tao::event::Event::WindowEvent {
            event: tao::event::WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{is_expected_local_syllabus_url, serve_fallback};
    use axum::http::{StatusCode, Uri};

    #[test]
    fn accepts_only_the_exact_local_syllabus_url_shape() {
        let valid = reqwest::Url::parse("http://127.0.0.1:43123/api/syllabus/course-id").unwrap();
        assert!(is_expected_local_syllabus_url(&valid, 43123));

        for value in [
            "http://127.0.0.1:43123/api/syllabus/",
            "http://127.0.0.1:43123/api/syllabus/course/extra",
            "http://127.0.0.1:43123/api/syllabus-extra/course",
            "http://127.0.0.1:43123/api/syllabus/course?token=value",
            "http://127.0.0.1:43124/api/syllabus/course",
            "http://user@127.0.0.1:43123/api/syllabus/course",
        ] {
            let url = reqwest::Url::parse(value).unwrap();
            assert!(!is_expected_local_syllabus_url(&url, 43123), "{value}");
        }
    }

    #[tokio::test]
    async fn unknown_api_paths_do_not_fall_back_to_the_spa() {
        let response = serve_fallback(Uri::from_static("/api/missing")).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
