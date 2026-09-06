use crate::models::catalog::RawCatalogPage;
use crate::services::session_manager::delete_session;
use crate::state::AppState;
use axum::http::StatusCode;
use bytes::Bytes;
use reqwest::Response;
use serde::de::DeserializeOwned;

pub async fn validate_tis_response(
    res: Response,
    token: &str,
    state: &AppState,
) -> Result<Bytes, StatusCode> {
    if response_requires_login(&res) {
        return delete_session_and_error(token, state);
    }

    let bytes = res
        .bytes()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if body_is_login_page(&bytes) {
        return delete_session_and_error(token, state);
    }

    Ok(bytes)
}

pub fn response_requires_login(response: &Response) -> bool {
    response.status() == StatusCode::UNAUTHORIZED
        || response.status().is_redirection()
        || response.url().host_str() == Some("cas.sustech.edu.cn")
}

pub fn body_is_login_page(body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body);
    text.contains("id=\"casLoginForm\"") || text.contains("cas.sustech.edu.cn/cas/login")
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

    let start_year = semester[..4].parse::<u16>().ok()?;
    let end_year = semester[5..9].parse::<u16>().ok()?;
    if start_year.checked_add(1) != Some(end_year) {
        return None;
    }

    Some(semester.split_at(9))
}

fn delete_session_and_error(token: &str, state: &AppState) -> Result<Bytes, StatusCode> {
    delete_session(state, token);
    Err(StatusCode::UNAUTHORIZED)
}

pub async fn query_catalog_page(
    state: &AppState,
    cookie: &str,
    token: &str,
    year: &str,
    season: &str,
    page_num: i64,
    page_size: i32,
) -> Result<RawCatalogPage, anyhow::Error> {
    let payload = [
        ("p_xn", year.to_string()),
        ("p_xq", season.to_string()),
        ("p_chaxunpylx", "3".to_string()),
        ("pageNum", page_num.to_string()),
        ("pageSize", page_size.to_string()),
    ];

    let page = send_request(
        state
            .http_client
            .post("https://tis.sustech.edu.cn/Xsxktz/queryRwxxcxList")
            .header(reqwest::header::COOKIE, cookie)
            .form(&payload),
        token,
        state,
    )
    .await?;
    Ok(page)
}

pub async fn send_request<T: DeserializeOwned>(
    req: reqwest::RequestBuilder,
    token: &str,
    state: &AppState,
) -> Result<T, anyhow::Error> {
    let response = req.send().await?;
    let bytes = validate_tis_response(response, token, state)
        .await
        .map_err(|e| anyhow::anyhow!("TIS validation failed: {e}"))?;
    let data = serde_json::from_slice(&bytes)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::{body_is_login_page, split_semester};

    #[test]
    fn recognizes_cas_login_bodies() {
        assert!(body_is_login_page(b"<form id=\"casLoginForm\"></form>"));
        assert!(body_is_login_page(b"https://cas.sustech.edu.cn/cas/login"));
        assert!(!body_is_login_page(b"{\"list\":[]}"));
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
