use crate::{
    models::{
        grade::{
            GradeResponse, GradesResponse, RawGpaResponse, RawGradeResponse, SeasonGpa, YearGpa,
        },
        user::UserInfoResponse,
    },
    utils::tis::TisClient,
};
use std::collections::BTreeMap;

pub async fn fetch_user_info(tis: &TisClient) -> anyhow::Result<UserInfoResponse> {
    tis.json(tis.post("/UserManager/queryxsxx")).await
}

pub async fn grade_list(tis: &TisClient, level: &str) -> anyhow::Result<Vec<GradeResponse>> {
    let response: RawGradeResponse = tis
        .json(tis.post("/cjgl/grcjcx/grcjcx").json(&serde_json::json!({
            "pylx": level, "current": 1, "pageSize": 1000,
        })))
        .await?;
    Ok(response.content.list)
}

pub fn passed_codes(grades: &[GradeResponse]) -> std::collections::BTreeSet<String> {
    static PASS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)^(?:[ABCD][+-]?|P|PASS|合格|通过|免修|优秀|良好|中等|及格)$")
            .unwrap()
    });
    grades
        .iter()
        .filter(|g| g.grade.as_deref().is_some_and(|s| PASS.is_match(s.trim())))
        .map(|g| g.code.clone())
        .collect()
}

fn summarize(grades: Vec<GradeResponse>, raw: Option<RawGpaResponse>) -> GradesResponse {
    let mut years: BTreeMap<String, YearGpa> = BTreeMap::new();
    let mut result = GradesResponse {
        passed: passed_codes(&grades).into_iter().collect(),
        grades,
        gpa: None,
        ranking: None,
        years: vec![],
        summary_available: raw.is_some(),
    };
    let Some(raw) = raw else { return result };
    if let Some(overall) = raw.overall {
        result.gpa = overall.gpa;
        result.ranking = overall.ranking;
    }
    for term in raw.semesters {
        let year = years.entry(term.year.clone()).or_insert_with(|| YearGpa {
            year: term.year,
            year_gpa: None,
            seasons: Vec::new(),
        });
        year.year_gpa = term.year_gpa.or(year.year_gpa);
        year.seasons.push(SeasonGpa {
            season_name: term.full_name,
            season_gpa: term.season_gpa,
        });
    }
    result.years = years.into_values().rev().collect();
    result
}

pub async fn fetch_grades(tis: &TisClient, level: &str) -> anyhow::Result<GradesResponse> {
    let (grades, summary) = tokio::join!(
        grade_list(tis, level),
        tis.json(tis.post("/cjgl/xscjgl/xsgrcjcx/queryXnAndXqXfj"))
    );
    if tis.is_expired() {
        return Err(crate::utils::tis::TisError::Expired.into());
    }
    Ok(summarize(grades?, summary.ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_only_recognized_pass_grades() {
        let grades = [
            Some("A"),
            Some("P"),
            Some("F"),
            Some("不及格"),
            None,
            Some("通过"),
            Some("NP"),
        ]
        .iter()
        .enumerate()
        .map(|(i, grade)| {
            serde_json::from_value(
                serde_json::json!({"kcdm":format!("CS{i}"),"kcmc":"sample","xscj":grade,
                "xnxq":"2026-20271","kclb":"类别","xf":2,"yxmc":"学院"}),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
        assert_eq!(
            passed_codes(&grades),
            ["CS0", "CS1", "CS5"].map(str::to_owned).into()
        );
    }

    #[test]
    fn missing_gpa_does_not_discard_the_year_or_turn_into_zero() {
        let raw = serde_json::from_value(serde_json::json!({
            "xfjandpm":{"PJXFJ":null,"PM":null},
            "xnanxqxfj":[
                {"XN":"2025-2026","XNXQ":"2026夏季","XNXFJ":null,"XQXFJ":null},
                {"XN":"2025-2026","XNXQ":"2026春季","XNXFJ":3.5,"XQXFJ":3.4}
            ]
        }))
        .unwrap();
        let result = summarize(vec![], Some(raw));
        assert_eq!(result.gpa, None);
        assert_eq!(result.years[0].year_gpa, Some(3.5));
        assert_eq!(result.years[0].seasons[0].season_gpa, None);
        assert!(result.summary_available);
        assert!(!summarize(vec![], None).summary_available);
    }
}
