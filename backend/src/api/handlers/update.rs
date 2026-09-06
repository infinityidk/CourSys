use crate::api::error::AppError;
use crate::api::extractor::AuthSession;
use crate::models::update::UpdateRequest;
use crate::services::crawler_service::keep_alive;
use crate::state::AppState;
use axum::{Json, extract::State, http::StatusCode};
use std::time::{Duration, Instant};
use tracing::info;

pub async fn update_handler(
    State(state): State<AppState>,
    auth: AuthSession,
    Json(payload): Json<UpdateRequest>,
) -> Result<StatusCode, AppError> {
    if keep_alive(&state, &auth.session.tis_cookie, &auth.token)
        .await
        .is_err()
    {
        return Err(AppError::with_status(
            StatusCode::UNAUTHORIZED,
            anyhow::anyhow!("Session expired"),
        ));
    }
    let now = Instant::now();
    let mut last_update = state.last_update_request.lock().await;
    if let Some(last) = *last_update
        && now.duration_since(last) < Duration::from_mins(1)
    {
        return Err(AppError::with_status(
            StatusCode::TOO_MANY_REQUESTS,
            anyhow::anyhow!("Please wait before updating again"),
        ));
    }
    *last_update = Some(now);
    drop(last_update);

    let info_cache = &state.catalog_info_cache;
    let mut affected_semesters = Vec::new();
    for mut semester_entry in info_cache.iter_mut() {
        let semester = semester_entry.key().clone();
        let mut matched = false;
        for (course_id, dependencies) in semester_entry.value_mut().values_mut() {
            if course_id == &payload.id {
                *dependencies = None;
                matched = true;
            }
        }
        if matched {
            affected_semesters.push(semester);
        }
    }

    if affected_semesters.is_empty() {
        return Err(AppError::with_status(
            StatusCode::NOT_FOUND,
            anyhow::anyhow!("Course not found in catalog cache"),
        ));
    }

    for semester in &affected_semesters {
        state.compressed_catalog.remove(semester);
    }
    info!(
        course_id = %payload.id,
        semesters = affected_semesters.len(),
        "Cleared dependency cache"
    );
    Ok(StatusCode::OK)
}
