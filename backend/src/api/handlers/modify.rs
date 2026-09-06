use crate::api::error::AppError;
use axum::{Form, extract::State, http::StatusCode};
use serde_json::Value;

use crate::{
    api::extractor::AuthSession,
    models::actions::ModifyRequest,
    state::AppState,
    utils::tis::{send_request, split_semester},
};

pub async fn modify_handler(
    State(state): State<AppState>,
    auth: AuthSession,
    Form(payload): Form<ModifyRequest>,
) -> Result<StatusCode, AppError> {
    let (year, season) = split_semester(&payload.semester).ok_or_else(|| {
        AppError::with_status(
            StatusCode::BAD_REQUEST,
            anyhow::anyhow!("Invalid semester format"),
        )
    })?;

    let form_data = vec![
        ("p_pylx", payload.level),
        ("p_xn", year.to_string()),
        ("p_xq", season.to_string()),
        ("p_id", payload.id),
        ("p_xkxs", payload.coin.to_string()),
    ];

    let json: Value = send_request(
        state
            .http_client
            .post("https://tis.sustech.edu.cn/Xsxk/updXkxsByyx")
            .header(reqwest::header::COOKIE, &auth.session.tis_cookie)
            .form(&form_data),
        &auth.token,
        &state,
    )
    .await?;

    if json.get("jg").and_then(|v| v.as_str()) == Some("1") {
        Ok(StatusCode::OK)
    } else {
        Err(AppError::with_status(
            StatusCode::BAD_REQUEST,
            anyhow::anyhow!("Operation rejected by TIS"),
        ))
    }
}
