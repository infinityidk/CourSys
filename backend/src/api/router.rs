use crate::api::handlers::export::{export_image_handler, export_planner_handler};
use crate::api::handlers::schedule::schedule_handler;
use crate::api::handlers::{
    catalog::{catalog_handler, dependencies_handler, update_handler},
    enrollment::{modify_handler, quit_handler, select_handler},
    login::{login_handler, logout_handler, online_handler},
    marks::{mark, marks},
    meta::meta_handler,
    planner::solve,
    syllabus::{MAX_FILE, preview_doc, save_syllabus, syllabus_handler},
    user::{grades_handler, user_info_handler},
};
use crate::state::AppState;
use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    http::{HeaderMap, Method, StatusCode, header, uri::Authority},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use std::time::Duration;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::SizeAbove;
use tower_http::timeout::TimeoutLayer;

fn has_expected_local_origin(headers: &HeaderMap) -> bool {
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Ok(authority) = host.parse::<Authority>() else {
        return false;
    };
    let Some(port) = authority.port_u16() else {
        return false;
    };
    authority.as_str() == format!("127.0.0.1:{port}")
        && origin == format!("http://127.0.0.1:{port}")
}

async fn require_expected_local_origin(request: Request, next: Next) -> Response {
    if request.method() == Method::POST && !has_expected_local_origin(request.headers()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

pub fn create_router(state: AppState) -> Router {
    Router::new()
        .route(
            "/api/agent",
            get(crate::agent::status).post(crate::agent::toggle),
        )
        .route("/api/logout", post(logout_handler))
        .route("/api/select", post(select_handler))
        .route("/api/quit", post(quit_handler))
        .route("/api/mod", post(modify_handler))
        .route("/api/login", post(login_handler))
        .route("/api/online", post(online_handler))
        .route("/api/meta", get(meta_handler))
        .route("/api/user/info", get(user_info_handler))
        .route("/api/grades", get(grades_handler))
        .route("/api/marks", get(marks).post(mark))
        .route("/api/catalog", get(catalog_handler))
        .route("/api/dependencies", get(dependencies_handler))
        .route("/api/syllabus/{course_id}", get(syllabus_handler))
        .route("/api/schedule", get(schedule_handler))
        .route("/api/update", post(update_handler))
        .layer(DefaultBodyLimit::max(1024 * 10))
        .merge(
            Router::new()
                .route("/api/export/planner", post(export_planner_handler))
                .route("/api/solve", post(solve))
                .route("/api/export/image", post(export_image_handler))
                .layer(DefaultBodyLimit::max(1024 * 1024 * 10)),
        )
        .merge(
            Router::new()
                .route("/api/preview/doc", post(preview_doc))
                .route("/api/export/syllabus", post(save_syllabus))
                .layer(DefaultBodyLimit::max(MAX_FILE)),
        )
        .route_layer(middleware::from_fn(require_expected_local_origin))
        .route(
            "/mcp",
            post(crate::agent::serve)
                .layer(tower_http::limit::RequestBodyLimitLayer::new(128 * 1024)),
        )
        .layer(TimeoutLayer::with_status_code(
            StatusCode::GATEWAY_TIMEOUT,
            Duration::from_mins(10),
        ))
        .layer(CompressionLayer::new().compress_when(SizeAbove::new(1024)))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::has_expected_local_origin;
    use axum::http::{HeaderMap, HeaderValue, header};

    fn headers(host: &'static str, origin: &'static str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static(host));
        headers.insert(header::ORIGIN, HeaderValue::from_static(origin));
        headers
    }

    #[test]
    fn accepts_only_the_matching_loopback_origin_and_host() {
        assert!(has_expected_local_origin(&headers(
            "127.0.0.1:43123",
            "http://127.0.0.1:43123"
        )));
        assert!(!has_expected_local_origin(&headers(
            "127.0.0.1:43123",
            "https://127.0.0.1:43123"
        )));
        assert!(!has_expected_local_origin(&headers(
            "localhost:43123",
            "http://localhost:43123"
        )));
        assert!(!has_expected_local_origin(&HeaderMap::new()));
    }
}
