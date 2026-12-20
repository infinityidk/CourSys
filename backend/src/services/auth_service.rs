use crate::{models::auth::LoginRequest, utils::tis::TisError};
use regex::Regex;
use reqwest::{
    Client, StatusCode, Url,
    cookie::{CookieStore, Jar},
};
use std::{
    sync::{Arc, LazyLock},
    time::Duration,
};

const LOGIN_URL: &str =
    "https://cas.sustech.edu.cn/cas/login?service=https%3A%2F%2Ftis.sustech.edu.cn%2Fcas";
static EXECUTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"name=["']execution["'][^>]*value=["']([^"']+)["']"#).unwrap());

fn execution(body: &str) -> Result<&str, TisError> {
    EXECUTION
        .captures(body)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .ok_or(TisError::LoginChallenge)
}

fn warning_execution(status: StatusCode, body: &str) -> Result<&str, TisError> {
    // Some CAS deployments return a 4xx with the same error form.
    if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
        return Err(TisError::Unavailable);
    }
    if body.contains("Invalid credentials")
        || body.contains("用户名或密码错误")
        || body.contains("账号或密码错误")
    {
        return Err(TisError::InvalidLogin);
    }
    if status.is_success()
        && (body.contains("Authentication Succeeded with Warnings") || body.contains("认证警告"))
    {
        return execution(body);
    }
    Err(TisError::LoginChallenge)
}

pub async fn perform_cas_login(payload: LoginRequest) -> anyhow::Result<Client> {
    let jar = Arc::new(Jar::default());
    let client = Client::builder()
        .cookie_provider(jar.clone())
        .https_only(true)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            // An external service handles its own callback in the user-facing view.
            let url = attempt.url();
            if url.scheme() == "https" && url.port().is_none()
                && matches!(url.host_str(), Some("tis.sustech.edu.cn" | "cas.sustech.edu.cn"))
            {
                reqwest::redirect::Policy::default().redirect(attempt)
            } else {
                attempt.stop()
            }
        }))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/152.0.0.0 Safari/537.36")
        .build()?;

    let form = client
        .get(LOGIN_URL)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let request = client.post(LOGIN_URL).header("Referer", LOGIN_URL).form(&[
        ("username", payload.username.trim()),
        ("password", payload.password.as_str()),
        ("execution", execution(&form)?),
        ("_eventId", "submit"),
    ]);
    drop(payload);
    let response = request.send().await?;
    let final_url = if response.url().host_str() == Some("cas.sustech.edu.cn") {
        let status = response.status();
        let body = response.text().await?;
        let execution = warning_execution(status, &body)?;
        client
            .post(LOGIN_URL)
            .header("Referer", LOGIN_URL)
            .form(&[("execution", execution), ("_eventId", "proceed")])
            .send()
            .await?
            .error_for_status()?
            .url()
            .clone()
    } else {
        response.error_for_status()?.url().clone()
    };

    let tis = Url::parse("https://tis.sustech.edu.cn/authentication/main")?;
    if final_url.host_str() != tis.host_str()
        || jar.cookies(&tis).is_none()
        || final_url.path() == "/"
    {
        return Err(TisError::LoginChallenge.into());
    }
    Ok(client)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_form_and_separates_invalid_credentials_from_other_cas_prompts() {
        assert_eq!(
            execution(r#"<input name="execution" type="hidden" value="sample">"#).unwrap(),
            "sample"
        );
        assert!(execution("<html></html>").is_err());
        assert!(matches!(
            warning_execution(StatusCode::OK, "<div>Invalid credentials.</div>"),
            Err(TisError::InvalidLogin)
        ));
        assert!(matches!(
            warning_execution(StatusCode::OK, "<form></form>"),
            Err(TisError::LoginChallenge)
        ));
    }

    #[test]
    fn handles_status_codes_before_continuing_a_warning() {
        let form =
            r#"Authentication Succeeded with Warnings <input name="execution" value="sample">"#;
        assert_eq!(warning_execution(StatusCode::OK, form).unwrap(), "sample");
        assert!(matches!(
            warning_execution(StatusCode::UNAUTHORIZED, "Invalid credentials."),
            Err(TisError::InvalidLogin)
        ));
        assert!(matches!(
            warning_execution(StatusCode::FORBIDDEN, form),
            Err(TisError::LoginChallenge)
        ));
        assert!(matches!(
            warning_execution(StatusCode::SERVICE_UNAVAILABLE, form),
            Err(TisError::Unavailable)
        ));
    }
}
