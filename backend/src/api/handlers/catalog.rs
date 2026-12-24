use crate::{
    api::{error::AppError, extractor::AuthSession},
    models::catalog::{CatalogResponse, DependencyRequest, SemesterRequest},
    services::{catalog_service::Lookup, prerequisites::Clauses},
    utils::tis::split_semester,
};
use axum::{Json, extract::Query, http::StatusCode};
use std::sync::Arc;

pub async fn catalog_handler(
    AuthSession(session): AuthSession,
    Query(payload): Query<SemesterRequest>,
) -> Result<Json<Arc<CatalogResponse>>, AppError> {
    split_semester(&payload.semester).ok_or_else(|| AppError::bad_request("学期格式有误"))?;
    Ok(Json(
        session
            .catalog
            .courses(
                &session.tis,
                session.profile().await?,
                &payload.semester,
                true,
            )
            .await?,
    ))
}

async fn lookup(
    AuthSession(session): AuthSession,
    query: DependencyRequest,
    refresh: bool,
) -> Result<Json<Clauses>, AppError> {
    match session
        .catalog
        .dependencies(&session.tis, &query.semester, &query.id, refresh)
        .await?
    {
        Lookup::Ready(deps) => Ok(Json(deps)),
        Lookup::Missing => Err(AppError::new(
            StatusCode::NOT_FOUND,
            "请刷新本学期的课程目录",
        )),
        Lookup::TooSoon => Err(AppError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "该课程刚刚更新过，请稍后再试",
        )),
    }
}

pub async fn dependencies_handler(
    auth: AuthSession,
    Query(query): Query<DependencyRequest>,
) -> Result<Json<Clauses>, AppError> {
    lookup(auth, query, false).await
}

pub async fn update_handler(
    auth: AuthSession,
    Json(query): Json<DependencyRequest>,
) -> Result<Json<Clauses>, AppError> {
    lookup(auth, query, true).await
}
