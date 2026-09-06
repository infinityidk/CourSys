use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
};
use axum_extra::extract::cookie::CookieJar;

use crate::{models::session::UserSession, state::AppState};

pub struct AuthSession {
    pub token: String,
    pub session: UserSession,
}

impl FromRequestParts<AppState> for AuthSession {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar
            .get("token")
            .map(|cookie| cookie.value().to_string())
            .ok_or(StatusCode::UNAUTHORIZED)?;

        let session = crate::services::session_manager::get_session(state, &token)
            .map_err(|_| StatusCode::UNAUTHORIZED)?;

        Ok(Self { token, session })
    }
}

#[cfg(test)]
mod tests {
    use super::AuthSession;
    use crate::{
        models::session::UserSession, services::session_manager::create_session, state::AppState,
    };
    use axum::{
        extract::FromRequestParts,
        http::{Request, header},
    };

    fn state_with_session() -> (AppState, String) {
        let state = AppState::new();
        let token = create_session(
            &state,
            UserSession {
                tis_cookie: "test-cookie".to_string(),
                syllabus_token: "syllabus-token".to_string(),
                last_active: 0,
            },
        );
        (state, token)
    }

    #[tokio::test]
    async fn rejects_main_session_tokens_in_query_parameters() {
        let (state, token) = state_with_session();
        let request = Request::builder()
            .uri(format!("/api/catalog?token={token}"))
            .body(())
            .unwrap();
        let (mut parts, _) = request.into_parts();

        assert!(
            AuthSession::from_request_parts(&mut parts, &state)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn accepts_main_session_tokens_from_cookies() {
        let (state, token) = state_with_session();
        let request = Request::builder()
            .uri("/api/catalog")
            .header(header::COOKIE, format!("token={token}"))
            .body(())
            .unwrap();
        let (mut parts, _) = request.into_parts();

        let auth = AuthSession::from_request_parts(&mut parts, &state)
            .await
            .unwrap();
        assert_eq!(auth.token, token);
    }
}
