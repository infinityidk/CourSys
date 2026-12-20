use crate::{
    api::{error::AppError, extractor::AuthSession},
    models::auth::{LoginRequest, LoginResponse},
    services::auth_service::perform_cas_login,
    state::{AppState, SESSION_TTL},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header::SET_COOKIE},
};

fn cookie(token: &str, max_age: u64) -> Result<HeaderMap, AppError> {
    let mut headers = HeaderMap::new();
    let secure = if std::env::var("APP_ENV").as_deref() == Ok("production") {
        "; Secure"
    } else {
        ""
    };
    let value = format!("token={token}; HttpOnly; Path=/; SameSite=Lax{secure}; Max-Age={max_age}");
    headers.insert(SET_COOKIE, value.parse()?);
    Ok(headers)
}

pub async fn login_handler(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<(HeaderMap, Json<LoginResponse>), AppError> {
    if payload.username.trim().is_empty() || payload.password.is_empty() {
        return Err(AppError::bad_request("请填写学号和密码"));
    }
    let account = super::marks::account_key(&payload.username);
    let token = state.sign_in(perform_cas_login(payload).await?, account);
    let expires_in = SESSION_TTL.as_secs();
    Ok((
        cookie(&token, expires_in)?,
        Json(LoginResponse { expires_in }),
    ))
}

pub async fn logout_handler(
    State(state): State<AppState>,
    AuthSession(session): AuthSession,
) -> Result<(HeaderMap, StatusCode), AppError> {
    state.sign_out(&session.token);
    Ok((cookie("", 0)?, StatusCode::NO_CONTENT))
}

pub async fn online_handler(
    State(state): State<AppState>,
    AuthSession(session): AuthSession,
) -> Result<(HeaderMap, StatusCode), AppError> {
    session
        .tis
        .bytes(session.tis.post("/component/online"))
        .await?;
    if !state.renew(&session.token) {
        return Err(AppError::expired());
    }
    Ok((
        cookie(&session.token, SESSION_TTL.as_secs())?,
        StatusCode::NO_CONTENT,
    ))
}
