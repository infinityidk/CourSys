use crate::{
    api::{error::AppError, extractor::AuthSession},
    models::auth::LoginRequest,
    services::auth_service::perform_cas_login,
    state::{AppState, SESSION_TTL},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header::SET_COOKIE},
};

fn session_response(token: &str, max_age: u64) -> Result<(HeaderMap, StatusCode), AppError> {
    let mut headers = HeaderMap::new();
    let secure = if std::env::var("APP_ENV").as_deref() == Ok("production") {
        "; Secure"
    } else {
        ""
    };
    let value = format!("token={token}; HttpOnly; Path=/; SameSite=Lax{secure}; Max-Age={max_age}");
    headers.insert(SET_COOKIE, value.parse()?);
    Ok((headers, StatusCode::NO_CONTENT))
}

pub async fn login_handler(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<(HeaderMap, StatusCode), AppError> {
    if payload.username.trim().is_empty() || payload.password.is_empty() {
        return Err(AppError::bad_request("请填写学号和密码"));
    }
    let account = super::marks::account_key(&payload.username);
    let token = state.sign_in(perform_cas_login(payload).await?, account);
    session_response(&token, SESSION_TTL.as_secs())
}

pub async fn logout_handler(
    State(state): State<AppState>,
    AuthSession(session): AuthSession,
) -> Result<(HeaderMap, StatusCode), AppError> {
    state.sign_out(&session.token);
    session_response("", 0)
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
    session_response(&session.token, SESSION_TTL.as_secs())
}
