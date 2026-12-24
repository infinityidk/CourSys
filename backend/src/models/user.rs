use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Default, Clone, Deserialize, Serialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/UserInfoResponse.ts")]
pub struct UserInfoResponse {
    #[serde(rename(deserialize = "PYLX"))]
    pub level: String,
    #[serde(rename(deserialize = "NJMC"))]
    pub grade: Option<String>,
    #[serde(rename(deserialize = "YXMC"))]
    pub department: Option<String>,
    #[serde(rename(deserialize = "ZYMC"))]
    pub major: Option<String>,
}

impl UserInfoResponse {
    // Commas separate alternatives. Semicolons join conditions. None means
    // an unknown field or insufficient profile data, never a definitive ban.
    fn matches(&self, rule: &str) -> Option<bool> {
        let mut matched = Some(true);
        for field in rule
            .split([';', '；'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let (key, value) = field.split_once([':', '：']).unwrap_or_default();
            let value = value.trim();
            let test = match key.trim() {
                "年级" | "grade" => self.grade.as_deref().map(|v| v == value),
                "学院" | "department" => self.department.as_deref().map(|v| v == value),
                "专业" | "major" => self.major.as_deref().map(|v| v == value),
                "层次" | "level" => match value {
                    "本科" | "本科生" => Some(self.level == "1"),
                    "研究生" => Some(self.level == "2"),
                    "硕士" | "博士" | "硕士生" | "博士生" => {
                        (self.level == "1").then_some(false)
                    }
                    _ => Some(self.level == value),
                },
                _ => None,
            };
            if value.is_empty() || test.is_none() {
                matched = None;
            } else if test == Some(false) {
                return Some(false);
            }
        }
        matched
    }

    pub fn restricted(&self, allowed: Option<&str>, denied: Option<&str>) -> Option<bool> {
        let rules = |s: Option<&str>| {
            s.unwrap_or_default()
                .split([',', '，'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| self.matches(s))
                .collect::<Vec<_>>()
        };
        let allow = rules(allowed);
        let deny = rules(denied);
        if deny.contains(&Some(true))
            || (!allow.is_empty() && allow.iter().all(|v| *v == Some(false)))
        {
            return Some(true);
        }
        if deny.contains(&None) || (allow.contains(&None) && !allow.contains(&Some(true))) {
            return None;
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::UserInfoResponse;
    #[test]
    fn restrictions_preserve_alternatives_and_unknown_fields() {
        let mut user = UserInfoResponse {
            level: "1".into(),
            grade: Some("2024".into()),
            department: Some("数学系".into()),
            major: Some("数学与应用数学".into()),
        };
        assert_eq!(
            user.restricted(
                Some("年级:2026;学院:数学系;,年级:2024;专业:数学与应用数学;"),
                None
            ),
            Some(false)
        );
        assert_eq!(
            user.restricted(Some("年级:2026;学院:数学系;，层次：硕士；"), None),
            Some(true)
        );
        assert_eq!(
            user.restricted(None, Some("年级:2024;学院:数学系;")),
            Some(true)
        );
        assert_eq!(
            user.restricted(None, Some("年级:2024;学院:未知院系;")),
            Some(false)
        );
        assert_eq!(
            user.restricted(Some("年级:2024;书院:测试书院;"), None),
            None
        );
        user.major = None;
        assert_eq!(user.restricted(Some("专业:计算机;"), None), None);
        user.level = "2".into();
        assert_eq!(user.restricted(Some("层次:博士;"), None), None);
    }
}
