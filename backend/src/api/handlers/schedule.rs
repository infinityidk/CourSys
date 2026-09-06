use crate::api::error::AppError;
use crate::{
    api::extractor::AuthSession,
    models::schedule::{RawScheduleResponse, ScheduleRequest, ScheduleResponse},
    state::AppState,
    utils::parser::{parse_course_sequence, parse_info, parse_slots},
    utils::tis::{send_request, split_semester},
};
use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};

pub async fn schedule_handler(
    State(state): State<AppState>,
    auth: AuthSession,
    Query(payload): Query<ScheduleRequest>,
) -> Result<Json<(String, Vec<ScheduleResponse>)>, AppError> {
    let (year, season) = split_semester(&payload.semester).ok_or_else(|| {
        AppError::with_status(
            StatusCode::BAD_REQUEST,
            anyhow::anyhow!("Invalid semester format"),
        )
    })?;
    let response: RawScheduleResponse = send_request(
        state
            .http_client
            .post("https://tis.sustech.edu.cn/Xsxk/queryYxkc")
            .header(reqwest::header::COOKIE, &auth.session.tis_cookie)
            .form(&vec![
                ("p_xn", year.to_string()),
                ("p_xq", season.to_string()),
            ]),
        &auth.token,
        &state,
    )
    .await?;

    let total_coin = response
        .settings
        .first()
        .ok_or_else(|| anyhow::anyhow!("Invalid schedule response: missing enrollment settings"))?
        .total_coin
        .clone();

    let responses = response
        .courses
        .into_iter()
        .map(|item| -> Result<ScheduleResponse, anyhow::Error> {
            let (class, group) = parse_course_sequence(&item.seq)?;
            Ok(ScheduleResponse {
                class,
                group,
                code: item.code,
                name: item.name,
                credits: item.credits,
                category: item.category,
                nature: item.nature,
                department: item.department,
                teacher: item.teacher,
                slots: parse_slots(Some(&item.slots)),
                language: item.language,
                info: parse_info(&item.info),
                id: item.id,
                undergraduate_number: item.undergraduate_number,
                graduate_number: item.graduate_number,
                male_number: item.male_number,
                female_number: item.female_number,
                undergraduate_capacity: item.undergraduate_capacity,
                graduate_capacity: item.graduate_capacity,
                grade_type: item.grade_type,
                coin: item.coin,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Json((total_coin, responses)))
}
