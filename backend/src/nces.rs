//! Only the NCES sign-in initiated by the campus button may use school SSO.
//! All other navigation stays in the isolated web view.
use reqwest::{Response, StatusCode, Url, header::LOCATION};
use std::cell::Cell;

pub const SITE: &str = "https://ncesnext.com";
// A completed navigation alone doesn't mean the NCES app has loaded its account.
// Return only a status, never the identity or any contents of a sign-in form.
pub const ACCOUNT_STATE: &str = r#"(doc => {
  if (doc.location.origin !== 'https://ncesnext.com') return null
  if (/anubis|making sure you.re not a bot|安全验证/i.test(doc.title)) return 'verify'
  const header = doc.querySelector('header.app-header .nav-account')
  if (!header) return null
  return header.querySelector('.user-menu-button') ? 'member' : 'login'
})"#;

const PROVIDER: &str = "cra-cas-proxy-direct";
const SERVICE: &str = "https://cas-proxy.cra.moe/callback";

pub fn trusted(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some("ncesnext.com" | "sso.cra.ac.cn" | "cas-proxy.cra.moe" | "cas.sustech.edu.cn")
        )
}

pub fn browsing(url: &Url) -> bool {
    trusted(url)
        && url.host_str() == Some("ncesnext.com")
        && !matches!(url.path().trim_end_matches('/'), "/signin" | "/signup")
        && !url.path().starts_with("/api/")
}

pub fn destination(code: &str, sign_in: bool) -> Url {
    let mut search = Url::parse(SITE).unwrap();
    if !code.is_empty() {
        search.set_path("/search/");
        search.query_pairs_mut().append_pair("q", code);
    }
    if !sign_in {
        return search;
    }
    // Same public entry and return path as NCES's "CRA SSO / SUSTech CAS" link.
    let mut login = Url::parse(SITE).unwrap();
    login.set_path("/api/v1/auth/oauth/cra");
    login
        .query_pairs_mut()
        .append_pair("next", search.as_str().strip_prefix(SITE).unwrap())
        .append_pair("frontend_origin", SITE);
    login
}

pub fn campus_request(url: &Url) -> bool {
    trusted(url)
        && url.host_str() == Some("cas.sustech.edu.cn")
        && url.path() == "/cas/login"
        && url.fragment().is_none()
        && url.query_pairs().eq([("service".into(), SERVICE.into())])
}

// A login page or a consent prompt belongs in the web view. Only a redirect
// to the registered service can finish this step without user interaction.
pub fn school_redirect(response: &Response) -> Option<Url> {
    if !matches!(response.status(), StatusCode::FOUND | StatusCode::SEE_OTHER) {
        return None;
    }
    let location = response.headers().get(LOCATION)?.to_str().ok()?;
    let (base, query) = location.split_once('?')?;
    if base != SERVICE || query.is_empty() || query.contains('#') {
        return None;
    }
    Url::parse(location).ok()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Provider,
    Authorization,
    School,
    Done,
}

pub struct SignIn(Cell<Step>);

pub enum Route {
    Follow,
    GoTo(Url),
    School,
}

impl SignIn {
    pub fn new(campus: bool) -> Self {
        Self(Cell::new(if campus { Step::Provider } else { Step::Done }))
    }

    pub fn route(&self, url: &Url) -> Route {
        if !trusted(url) {
            return Route::Follow;
        }
        if browsing(url) {
            self.0.set(Step::Done);
        }
        match (self.0.get(), url.host_str(), url.path()) {
            (
                Step::Provider,
                Some("sso.cra.ac.cn"),
                "/realms/cra-service-realm/protocol/openid-connect/auth",
            ) => {
                self.0.set(Step::Authorization);
                // Keycloak's documented identity provider selector. Keep the request
                // created by NCES intact, including any existing provider choice.
                if !url.query_pairs().any(|(key, _)| key == "kc_idp_hint") {
                    let mut direct = url.clone();
                    direct
                        .query_pairs_mut()
                        .append_pair("kc_idp_hint", PROVIDER);
                    return Route::GoTo(direct);
                }
            }
            (Step::Authorization, Some("cas-proxy.cra.moe"), "/authorize") => {
                self.0.set(Step::School);
            }
            (Step::School, Some("cas.sustech.edu.cn"), _) => {
                self.0.set(Step::Done);
                if campus_request(url) {
                    return Route::School;
                }
            }
            _ => {}
        }
        Route::Follow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRA: &str = "https://sso.cra.ac.cn/realms/cra-service-realm/protocol/openid-connect/auth";
    const AUTHORIZE: &str = "https://cas-proxy.cra.moe/authorize";
    const SCHOOL: &str =
        "https://cas.sustech.edu.cn/cas/login?service=https%3A%2F%2Fcas-proxy.cra.moe%2Fcallback";

    #[test]
    fn mcp_sign_in_returns_to_the_nces_homepage() {
        let entry = destination("", true);
        assert_eq!(entry.path(), "/api/v1/auth/oauth/cra");
        let (_, next) = entry.query_pairs().find(|(key, _)| key == "next").unwrap();
        assert_eq!(next, "/");
        assert!(browsing(&entry.join(&next).unwrap()));
        assert!(!browsing(&entry.join("/signin").unwrap()));
    }

    #[test]
    fn returns_to_the_exact_course_search_in_both_modes() {
        for code in ["STA5007", "CS 101+&?#", "测试"] {
            let guest = destination(code, false);
            let campus = destination(code, true);
            assert!(browsing(&guest));
            assert!(!browsing(&campus));
            assert_eq!(guest.path(), "/search/");
            assert_eq!(guest.query_pairs().next().unwrap().1, code);
            assert_eq!(campus.path(), "/api/v1/auth/oauth/cra");
            let mut query = campus.query_pairs();
            let (name, next) = query.next().unwrap();
            assert_eq!(name, "next");
            assert_eq!(campus.join(&next).unwrap(), guest);
            assert_eq!(
                query.next().unwrap(),
                ("frontend_origin".into(), SITE.into())
            );
        }
    }

    #[test]
    fn only_the_explicit_campus_flow_can_request_school_sso_once() {
        let cra = Url::parse(&format!("{CRA}?client_id=sample")).unwrap();
        let proxy = Url::parse(AUTHORIZE).unwrap();
        let school = Url::parse(SCHOOL).unwrap();
        let guest = SignIn::new(false);
        for url in [&cra, &proxy, &school] {
            assert!(matches!(guest.route(url), Route::Follow));
        }
        let login = SignIn::new(true);
        assert!(matches!(login.route(&school), Route::Follow));
        let Route::GoTo(url) = login.route(&cra) else {
            panic!()
        };
        assert_eq!(url.as_str(), format!("{cra}&kc_idp_hint={PROVIDER}"));
        assert!(matches!(login.route(&url), Route::Follow));
        assert!(matches!(login.route(&proxy), Route::Follow));
        assert!(matches!(login.route(&school), Route::School));
        assert!(matches!(login.route(&school), Route::Follow));
        assert!(matches!(login.route(&cra), Route::Follow));
    }

    #[test]
    fn reauthentication_and_consent_are_left_to_the_school() {
        assert!(campus_request(&Url::parse(SCHOOL).unwrap()));
        for extra in [
            "&warn=true",
            "&renew=true",
            "&service=other",
            "/other",
            "#fragment",
        ] {
            assert!(!campus_request(
                &Url::parse(&format!("{SCHOOL}{extra}")).unwrap()
            ));
        }
    }

    #[test]
    fn automatic_sign_in_only_continues_on_a_service_redirect() {
        let response = |status: u16, location: &str| -> Response {
            axum::http::Response::builder()
                .status(status)
                .header(LOCATION, location)
                .body("")
                .unwrap()
                .into()
        };
        let target = format!("{SERVICE}?example");
        for status in [302, 303] {
            let url = school_redirect(&response(status, &target)).unwrap();
            assert_eq!(url.as_str(), target);
        }
        for status in [200, 401, 403, 500] {
            assert!(school_redirect(&response(status, &target)).is_none());
        }
        for url in [
            SERVICE,
            "https://cas-proxy.cra.moe/callback?",
            "https://cas-proxy.cra.moe/callback?q#fragment",
            "https://cas-proxy.cra.moe/authorize",
            "https://other.cra.moe/callback?q",
            "http://cas-proxy.cra.moe/callback?a",
        ] {
            assert!(school_redirect(&response(302, url)).is_none());
        }
    }

    #[test]
    fn only_official_https_pages_can_open_inside_the_panel() {
        for url in [SITE, CRA, AUTHORIZE, SCHOOL] {
            assert!(trusted(&Url::parse(url).unwrap()));
        }
        for url in [
            "https://ncesnext.com.other.org/",
            "https://other.cra.moe/",
            "https://ncesnext.com:444/",
            "http://ncesnext.com/",
            "https://example.org@ncesnext.com/",
            "http://127.0.0.1/",
        ] {
            assert!(!trusted(&Url::parse(url).unwrap()));
        }
    }
}
