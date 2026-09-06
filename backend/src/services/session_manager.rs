use std::time::{Duration, Instant};

use crate::models::session::UserSession;
use crate::state::AppState;
use uuid::Uuid;

pub fn get_session(state: &AppState, token: &str) -> Result<UserSession, anyhow::Error> {
    state
        .session_store
        .get(token)
        .filter(|r| r.0 > Instant::now())
        .map(|r| r.1.clone())
        .ok_or_else(|| {
            state.session_store.remove(token);
            anyhow::anyhow!("Session not found or expired")
        })
}

pub fn get_session_by_syllabus_token(
    state: &AppState,
    syllabus_token: &str,
) -> Result<(String, UserSession), anyhow::Error> {
    let matching_session = state
        .session_store
        .iter()
        .find(|entry| entry.value().1.syllabus_token == syllabus_token)
        .map(|entry| {
            (
                entry.key().clone(),
                entry.value().0,
                entry.value().1.clone(),
            )
        });

    let (token, expires_at, session) =
        matching_session.ok_or_else(|| anyhow::anyhow!("Session not found or expired"))?;
    if expires_at <= Instant::now() {
        state.session_store.remove(&token);
        return Err(anyhow::anyhow!("Session not found or expired"));
    }

    Ok((token, session))
}

pub fn create_session(state: &AppState, session: UserSession) -> String {
    let _guard = state
        .session_creation_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.session_store.clear();
    let token = Uuid::new_v4().to_string();
    state.session_store.insert(
        token.clone(),
        (Instant::now() + Duration::from_hours(8), session),
    );
    token
}

pub fn renew_session_ttl(state: &AppState, token: &str) -> Result<(), anyhow::Error> {
    let mut entry = state
        .session_store
        .get_mut(token)
        .ok_or_else(|| anyhow::anyhow!("Session not found"))?;
    entry.0 = Instant::now() + Duration::from_hours(8);
    Ok(())
}

pub fn delete_session(state: &AppState, token: &str) {
    state.session_store.remove(token);
}

#[cfg(test)]
mod tests {
    use super::{create_session, get_session, get_session_by_syllabus_token};
    use crate::{models::session::UserSession, state::AppState};
    use std::time::Instant;

    fn session(syllabus_token: &str) -> UserSession {
        UserSession {
            tis_cookie: "test-cookie".to_string(),
            syllabus_token: syllabus_token.to_string(),
            last_active: 0,
        }
    }

    #[test]
    fn finds_only_the_scoped_syllabus_token() {
        let state = AppState::new();
        let main_token = create_session(&state, session("syllabus-token"));

        let (found_main_token, found_session) =
            get_session_by_syllabus_token(&state, "syllabus-token").unwrap();
        assert_eq!(found_main_token, main_token);
        assert_eq!(found_session.syllabus_token, "syllabus-token");
        assert!(get_session_by_syllabus_token(&state, &main_token).is_err());
    }

    #[test]
    fn removes_an_expired_scoped_session() {
        let state = AppState::new();
        state.session_store.insert(
            "main-token".to_string(),
            (Instant::now(), session("expired-syllabus-token")),
        );

        assert!(get_session_by_syllabus_token(&state, "expired-syllabus-token").is_err());
        assert!(!state.session_store.contains_key("main-token"));
    }

    #[test]
    fn creating_a_session_invalidates_the_previous_session() {
        let state = AppState::new();
        let first = create_session(&state, session("first-syllabus-token"));
        let second = create_session(&state, session("second-syllabus-token"));

        assert!(get_session(&state, &first).is_err());
        assert!(get_session(&state, &second).is_ok());
        assert_eq!(state.session_store.len(), 1);
    }
}
