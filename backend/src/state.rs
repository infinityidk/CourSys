use crate::{
    agent::{Agent, Desktop},
    services::catalog_service::CatalogCache,
};
use crate::{
    models::user::UserInfoResponse, services::academic::fetch_user_info, utils::tis::TisClient,
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

pub const SESSION_TTL: Duration = Duration::from_hours(8);

pub struct Session {
    pub agent: Agent,
    profile: tokio::sync::OnceCell<UserInfoResponse>,
    pub tis: TisClient,
    pub account: String,
    pub marks: tokio::sync::Mutex<()>,
    pub catalog: CatalogCache,
    pub enrollment: tokio::sync::Mutex<()>,
    pub token: String,
}

struct Active {
    session: Arc<Session>,
    expires: Instant,
}

// A desktop window owns at most one session. Replacing it also replaces the caches.
#[derive(Clone, Default)]
pub struct AppState(Arc<Mutex<Option<Active>>>, Option<Arc<Desktop>>);

impl Session {
    pub async fn profile(&self) -> anyhow::Result<&UserInfoResponse> {
        self.profile
            .get_or_try_init(|| fetch_user_info(&self.tis))
            .await
    }

    fn close(&self) {
        self.tis.expire();
        self.agent.close();
    }
}

impl AppState {
    pub fn new(desktop: Option<Arc<Desktop>>) -> Self {
        Self(Default::default(), desktop)
    }

    pub fn current_session(&self) -> Option<Arc<Session>> {
        self.active().as_ref().map(|a| a.session.clone())
    }

    pub fn shutdown(&self) {
        if let Some(active) = self.active().take() {
            active.session.close();
        }
    }

    fn active(&self) -> std::sync::MutexGuard<'_, Option<Active>> {
        let mut slot = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(active) = slot.as_ref()
            && (active.expires <= Instant::now() || active.session.tis.is_expired())
        {
            active.session.close();
            slot.take();
        }
        slot
    }

    pub fn sign_in(&self, client: reqwest::Client, account: String) -> String {
        let mut slot = self.active();
        if let Some(previous) = slot.take() {
            previous.session.close();
        }
        let token = Uuid::new_v4().to_string();
        let session = Arc::new(Session {
            profile: Default::default(),
            agent: Agent::new(self.1.clone(), &account),
            tis: TisClient::new(client),
            account,
            marks: tokio::sync::Mutex::default(),
            catalog: CatalogCache::default(),
            enrollment: tokio::sync::Mutex::default(),
            token: token.clone(),
        });
        *slot = Some(Active {
            session,
            expires: Instant::now() + SESSION_TTL,
        });
        token
    }

    pub fn session(&self, token: &str) -> Option<Arc<Session>> {
        self.active()
            .as_ref()
            .filter(|a| a.session.token == token)
            .map(|a| a.session.clone())
    }

    // Bind a native sign-in to the workspace which opened it. Closing the
    // workspace must not keep the previous user's school session alive.
    pub fn campus_login(&self) -> std::sync::Weak<Session> {
        self.active()
            .as_ref()
            .map(|a| Arc::downgrade(&a.session))
            .unwrap_or_default()
    }

    pub fn renew(&self, token: &str) -> bool {
        let mut slot = self.active();
        let Some(a) = slot.as_mut().filter(|a| a.session.token == token) else {
            return false;
        };
        a.expires = Instant::now() + SESSION_TTL;
        true
    }

    pub fn sign_out(&self, token: &str) {
        let mut slot = self.active();
        if let Some(a) = slot.as_ref().filter(|a| a.session.token == token) {
            a.session.close();
            slot.take();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expired_session_cannot_be_renewed() {
        let state = AppState::default();
        let token = state.sign_in(reqwest::Client::new(), "test".into());
        state.active().as_mut().unwrap().expires = Instant::now();
        assert!(!state.renew(&token));
        assert!(state.session(&token).is_none());
    }

    #[test]
    fn an_open_campus_login_cannot_follow_a_change_of_account() {
        let state = AppState::default();
        assert!(state.campus_login().upgrade().is_none());
        let first = state.sign_in(reqwest::Client::new(), "first".into());
        let login = state.campus_login();
        let pending = state.session(&first).unwrap();
        state.sign_in(reqwest::Client::new(), "second".into());
        assert!(login.upgrade().unwrap().tis.is_expired());
        drop(pending);
        assert!(login.upgrade().is_none());
        let active = state.campus_login().upgrade().unwrap();
        assert!(!active.tis.is_expired());
        state.active().as_mut().unwrap().expires = Instant::now();
        assert!(state.campus_login().upgrade().is_none());
        assert!(active.tis.is_expired());
    }

    #[test]
    fn replacing_the_user_prevents_stale_requests_from_ending_the_new_session() {
        let state = AppState::default();
        let first = state.sign_in(reqwest::Client::new(), "test".into());
        let old = state.session(&first).unwrap();
        let second = state.sign_in(reqwest::Client::new(), "test".into());
        assert!(old.tis.is_expired());
        state.sign_out(&first);
        assert!(!state.renew(&first));
        assert!(state.renew(&second));
        state.sign_out(&second);
        assert!(state.session(&second).is_none());
    }
}
