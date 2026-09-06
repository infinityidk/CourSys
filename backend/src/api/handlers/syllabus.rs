use crate::api::error::AppError;
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use tracing::warn;

use crate::{
    services::session_manager::{delete_session, get_session_by_syllabus_token},
    state::AppState,
    utils::tis::{body_is_login_page, response_requires_login},
};

#[derive(Deserialize)]
pub struct SyllabusParams {
    pub syllabus_token: Option<String>,
}

pub async fn syllabus_handler(
    State(state): State<AppState>,
    Path(course_id): Path<String>,
    Query(params): Query<SyllabusParams>,
) -> Result<Response, AppError> {
    let syllabus_token = params.syllabus_token.as_deref().ok_or_else(|| {
        AppError::with_status(
            StatusCode::UNAUTHORIZED,
            anyhow::anyhow!("Session not found or expired"),
        )
    })?;
    let (token, session) = get_session_by_syllabus_token(&state, syllabus_token).map_err(|_| {
        AppError::with_status(
            StatusCode::UNAUTHORIZED,
            anyhow::anyhow!("Session not found or expired"),
        )
    })?;

    let mut syllabus_url = reqwest::Url::parse("https://tis.sustech.edu.cn/kck/kcxxwh/downFj")?;
    syllabus_url
        .query_pairs_mut()
        .append_pair("fjflag", "zwfj")
        .append_pair("kcid", &course_id);
    let response = state
        .http_client
        .get(syllabus_url)
        .header(header::COOKIE, &session.tis_cookie)
        .send()
        .await?;

    if response_requires_login(&response) {
        delete_session(&state, &token);
        return Err(AppError::with_status(
            StatusCode::UNAUTHORIZED,
            anyhow::anyhow!("Session expired"),
        ));
    }

    let status = response.status();
    let content_type = response.headers().get(header::CONTENT_TYPE).cloned();
    let content_disposition = response.headers().get(header::CONTENT_DISPOSITION).cloned();
    let content_type_text = content_type
        .as_ref()
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");

    if status == StatusCode::NO_CONTENT || response.content_length() == Some(0) {
        return Err(AppError::with_status(
            StatusCode::NOT_FOUND,
            anyhow::anyhow!("Syllabus not available"),
        ));
    }

    if !status.is_success() {
        warn!(%status, %course_id, "TIS syllabus request failed");
        let client_status = if status == StatusCode::NOT_FOUND {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::BAD_GATEWAY
        };
        return Err(AppError::with_status(
            client_status,
            anyhow::anyhow!("Syllabus request failed"),
        ));
    }

    if content_type_text.starts_with("text/")
        || content_type_text.contains("json")
        || content_type_text.contains("xhtml")
    {
        let body = response.bytes().await?;
        if body_is_login_page(&body) {
            delete_session(&state, &token);
            return Err(AppError::with_status(
                StatusCode::UNAUTHORIZED,
                anyhow::anyhow!("Session expired"),
            ));
        }
        return Err(AppError::with_status(
            StatusCode::NOT_FOUND,
            anyhow::anyhow!("Syllabus not available"),
        ));
    }

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        content_type.unwrap_or_else(|| HeaderValue::from_static("application/octet-stream")),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        content_disposition.unwrap_or_else(|| HeaderValue::from_static("inline")),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );

    Ok((headers, Body::from_stream(response.bytes_stream())).into_response())
}
