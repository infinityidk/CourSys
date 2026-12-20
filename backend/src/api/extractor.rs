use crate::state::{AppState, Session};
use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
};
use axum_extra::extract::cookie::CookieJar;
use std::sync::Arc;

pub struct AuthSession(pub Arc<Session>);

impl FromRequestParts<AppState> for AuthSession {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        CookieJar::from_headers(&parts.headers)
            .get("token")
            .and_then(|cookie| state.session(cookie.value()))
            .map(Self)
            .ok_or(StatusCode::UNAUTHORIZED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{Request, header};

    #[tokio::test]
    async fn only_cookies_can_authenticate_desktop_requests() {
        let state = AppState::default();
        let token = state.sign_in(reqwest::Client::new(), "test".into());
        let (mut parts, _) = Request::builder()
            .uri(format!("/api/catalog?token={token}"))
            .body(())
            .unwrap()
            .into_parts();
        assert!(
            AuthSession::from_request_parts(&mut parts, &state)
                .await
                .is_err()
        );
        parts
            .headers
            .insert(header::COOKIE, format!("token={token}").parse().unwrap());
        let AuthSession(session) = AuthSession::from_request_parts(&mut parts, &state)
            .await
            .unwrap();
        assert_eq!(session.token, token);
    }
}
