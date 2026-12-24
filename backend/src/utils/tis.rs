use crate::models::catalog::RawCatalogPage;
use axum::http::StatusCode;
use bytes::Bytes;
use reqwest::{Client, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use std::sync::atomic::{AtomicBool, Ordering};

pub const TIS: &str = "https://tis.sustech.edu.cn";

#[derive(Debug)]
pub enum TisError {
    Expired,
    InvalidLogin,
    LoginChallenge,
    Unavailable,
    InvalidResponse,
}

impl std::fmt::Display for TisError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for TisError {}

/// Owned by one signed-in user. The cookie jar follows upstream cookie rotations.
pub struct TisClient {
    client: Client,
    expired: AtomicBool,
    #[cfg(test)]
    pub test_origin: std::sync::OnceLock<String>,
}

impl TisClient {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            expired: AtomicBool::new(false),
            #[cfg(test)]
            test_origin: Default::default(),
        }
    }

    pub fn is_expired(&self) -> bool {
        self.expired.load(Ordering::Relaxed)
    }

    pub fn expire(&self) -> TisError {
        self.expired.store(true, Ordering::Relaxed);
        TisError::Expired
    }

    fn origin(&self) -> &str {
        #[cfg(test)]
        if let Some(origin) = self.test_origin.get() {
            return origin;
        }
        TIS
    }

    pub fn post(&self, path: &str) -> RequestBuilder {
        self.client.post(format!("{}{path}", self.origin()))
    }

    pub fn get(&self, path: &str) -> RequestBuilder {
        self.client.get(format!("{}{path}", self.origin()))
    }

    // Continue the user-selected CAS flow in the same school client. Leave
    // interactive challenges to CAS and never expose its cookie jar to NCES.
    pub async fn nces_redirect(&self, login: &reqwest::Url) -> Option<reqwest::Url> {
        if self.is_expired() || !crate::nces::campus_request(login) {
            return None;
        }
        let response = self
            .client
            .get(login.clone())
            .timeout(std::time::Duration::from_secs(6))
            .send()
            .await
            .ok()?;
        if self.is_expired() {
            return None;
        }
        crate::nces::school_redirect(&response)
    }

    pub async fn send(&self, request: RequestBuilder) -> anyhow::Result<Response> {
        if self.is_expired() {
            return Err(TisError::Expired.into());
        }
        let response = request.send().await.map_err(reqwest::Error::without_url)?;
        if response.status() == StatusCode::UNAUTHORIZED
            || response.status().is_redirection()
            || response.url().host_str() == Some("cas.sustech.edu.cn")
            || response.url().path() == "/"
        {
            return Err(self.expire().into());
        }
        Ok(response)
    }

    pub async fn bytes(&self, request: RequestBuilder) -> anyhow::Result<Bytes> {
        let response = self.send(request).await?;
        if !response.status().is_success() {
            return Err(TisError::Unavailable.into());
        }
        let bytes = response
            .bytes()
            .await
            .map_err(reqwest::Error::without_url)?;
        if body_is_login_page(&bytes) {
            return Err(self.expire().into());
        }
        Ok(bytes)
    }

    pub async fn json<T: DeserializeOwned>(&self, request: RequestBuilder) -> anyhow::Result<T> {
        let bytes = self.bytes(request).await?;
        serde_json::from_slice(&bytes).map_err(|_| TisError::InvalidResponse.into())
    }

    pub async fn catalog_page(
        &self,
        year: &str,
        season: &str,
        page: usize,
        size: usize,
    ) -> anyhow::Result<RawCatalogPage> {
        self.json(self.post("/Xsxktz/queryRwxxcxList").form(&[
            ("p_xn", year),
            ("p_xq", season),
            ("p_chaxunpylx", "3"),
            ("pageNum", &page.to_string()),
            ("pageSize", &size.to_string()),
        ]))
        .await
    }
}

pub fn body_is_login_page(body: &[u8]) -> bool {
    // Catalog JSON may contain course notes linking to CAS.
    if matches!(body.trim_ascii_start().first(), Some(b'{' | b'[')) {
        return false;
    }
    let text = String::from_utf8_lossy(body);
    text.contains("id=\"casLoginForm\"")
        || text.contains("cas.sustech.edu.cn/cas/login")
        || (text.contains("id=\"fm1\"") && text.contains("name=\"password\""))
        || text.contains("signmain_cas")
}

pub fn split_semester(semester: &str) -> Option<(&str, &str)> {
    let bytes = semester.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..9].iter().all(u8::is_ascii_digit)
        || !(b'1'..=b'3').contains(&bytes[9])
    {
        return None;
    }
    let start = semester[..4].parse::<u16>().ok()?;
    let end = semester[5..9].parse::<u16>().ok()?;
    (start + 1 == end).then(|| semester.split_at(9))
}

#[cfg(test)]
mod tests {
    use super::{body_is_login_page, split_semester};

    #[test]
    fn recognizes_cas_login_bodies() {
        assert!(body_is_login_page(b"<form id=\"casLoginForm\"></form>"));
        assert!(body_is_login_page(
            b"<form id=\"fm1\"><input name=\"password\"></form>"
        ));
        assert!(body_is_login_page(b"https://cas.sustech.edu.cn/cas/login"));
        assert!(!body_is_login_page(b"{\"list\":[]}"));
        assert!(!body_is_login_page(
            br#" [{"note":"https://cas.sustech.edu.cn/cas/login"}]"#
        ));
    }

    #[test]
    fn splits_valid_semesters() {
        assert_eq!(split_semester("2026-20271"), Some(("2026-2027", "1")));
        assert_eq!(split_semester("2025-20263"), Some(("2025-2026", "3")));
    }

    #[test]
    fn rejects_invalid_semesters() {
        for semester in [
            "2026-2027",
            "2026/20271",
            "2026-20261",
            "2026-20274",
            "２０２６-20271",
        ] {
            assert_eq!(split_semester(semester), None, "{semester}");
        }
    }
}
