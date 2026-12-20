use crate::{
    api::{error::AppError, extractor::AuthSession},
    models::{
        grade::{GradeRequest, GradesResponse},
        user::UserInfoResponse,
    },
    services::academic::{fetch_grades, fetch_user_info},
};
use axum::{Json, extract::Query};

pub async fn user_info_handler(
    AuthSession(session): AuthSession,
) -> Result<Json<UserInfoResponse>, AppError> {
    Ok(Json(fetch_user_info(&session.tis).await?))
}

pub async fn grades_handler(
    AuthSession(session): AuthSession,
    Query(payload): Query<GradeRequest>,
) -> Result<Json<GradesResponse>, AppError> {
    Ok(Json(fetch_grades(&session.tis, &payload.level).await?))
}
