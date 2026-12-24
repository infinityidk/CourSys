use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Serialize, Deserialize)]
pub struct GradeRequest {
    pub level: String,
}

#[derive(Debug, Deserialize)]
pub struct RawGradeResponse {
    pub content: RawGradeContent,
}

#[derive(Debug, Deserialize)]
pub struct RawGradeContent {
    pub list: Vec<GradeResponse>,
}

#[derive(Debug, Deserialize, Serialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/GradeResponse.ts")]
pub struct GradeResponse {
    #[serde(rename(deserialize = "kcdm"))]
    pub code: String,
    #[serde(rename(deserialize = "kcmc"))]
    pub name: String,
    #[serde(rename(deserialize = "zzcj"))]
    pub score: Option<String>,
    #[serde(rename(deserialize = "xscj"))]
    pub grade: Option<String>,
    #[serde(rename(deserialize = "xnxq"))]
    pub semester: String,
    #[serde(rename(deserialize = "kcxz"))]
    pub nature: Option<String>,
    #[serde(rename(deserialize = "kclb"))]
    pub category: String,
    #[serde(rename(deserialize = "xf"))]
    pub credits: f64,
    #[serde(rename(deserialize = "yxmc"))]
    pub department: String,
    #[serde(rename(deserialize = "pm"))]
    pub ranking: Option<String>,
    #[serde(rename(deserialize = "zrs"))]
    pub students: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawGpaOverall {
    #[serde(rename = "PJXFJ")]
    pub gpa: Option<f64>,
    #[serde(rename = "PM")]
    pub ranking: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawGpaSemester {
    #[serde(rename = "XN")]
    pub year: String,
    #[serde(rename = "XNXFJ")]
    pub year_gpa: Option<f64>,
    #[serde(rename = "XNXQ")]
    pub full_name: String,
    #[serde(rename = "XQXFJ")]
    pub season_gpa: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct RawGpaResponse {
    #[serde(rename = "xfjandpm")]
    pub overall: Option<RawGpaOverall>,
    #[serde(rename = "xnanxqxfj")]
    pub semesters: Vec<RawGpaSemester>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/SeasonGpa.ts")]
pub struct SeasonGpa {
    pub season_name: String,
    pub season_gpa: Option<f64>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/YearGpa.ts")]
pub struct YearGpa {
    pub year: String,
    pub year_gpa: Option<f64>,
    pub seasons: Vec<SeasonGpa>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/GradesResponse.ts")]
pub struct GradesResponse {
    pub passed: Vec<String>,
    pub summary_available: bool,
    pub gpa: Option<f64>,
    pub ranking: Option<String>,
    pub years: Vec<YearGpa>,
    pub grades: Vec<GradeResponse>,
}

#[cfg(test)]
mod tests {
    use super::{RawGpaResponse, RawGradeResponse};

    #[test]
    fn rejects_incomplete_grade_and_gpa_payloads() {
        assert!(serde_json::from_str::<RawGradeResponse>(r#"{"content":{}}"#).is_err());
        assert!(serde_json::from_str::<RawGpaResponse>(r#"{"xfjandpm":{}}"#).is_err());
    }
}
