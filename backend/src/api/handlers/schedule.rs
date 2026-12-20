use crate::{
    api::{error::AppError, extractor::AuthSession},
    models::{
        catalog::SemesterRequest,
        schedule::{RawScheduleResponse, Schedule},
    },
    utils::tis::{TisClient, split_semester},
};
use axum::{Json, extract::Query};

pub async fn fetch_schedule(tis: &TisClient, semester: &str) -> Result<Schedule, AppError> {
    let (year, season) =
        split_semester(semester).ok_or_else(|| AppError::bad_request("学期格式有误"))?;
    let raw: RawScheduleResponse = tis
        .json(
            tis.post("/Xsxk/queryYxkc")
                .form(&[("p_xn", year), ("p_xq", season)]),
        )
        .await?;
    Ok(raw.try_into()?)
}

pub async fn schedule_handler(
    AuthSession(session): AuthSession,
    Query(payload): Query<SemesterRequest>,
) -> Result<Json<Schedule>, AppError> {
    Ok(Json(fetch_schedule(&session.tis, &payload.semester).await?))
}
