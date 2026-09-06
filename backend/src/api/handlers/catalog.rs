use crate::api::error::AppError;
use crate::{
    api::extractor::AuthSession, models::catalog::CatalogRequest,
    services::catalog_service::get_catalog, state::AppState, utils::tis::split_semester,
};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use reqwest::header;

pub async fn catalog_handler(
    State(state): State<AppState>,
    auth: AuthSession,
    Query(payload): Query<CatalogRequest>,
) -> Result<impl IntoResponse, AppError> {
    split_semester(&payload.semester).ok_or_else(|| {
        AppError::with_status(
            StatusCode::BAD_REQUEST,
            anyhow::anyhow!("Invalid semester format"),
        )
    })?;
    let compress = get_catalog(
        &state,
        &auth.session.tis_cookie,
        &auth.token,
        &payload.semester,
    )
    .await?;

    let headers = [
        (header::CONTENT_TYPE, "application/json"),
        (header::CONTENT_ENCODING, "br"),
    ];

    Ok((headers, compress))
}
