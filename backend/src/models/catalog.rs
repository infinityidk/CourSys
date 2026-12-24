use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const MAX_WEEK: i32 = 30;
pub const MAX_PERIOD: i32 = 11;

#[derive(Debug, Deserialize)]
pub struct SemesterRequest {
    pub semester: String,
}

#[derive(Debug, Deserialize)]
pub struct RawCatalogPage {
    #[serde(rename = "rwList")]
    pub courses: RawCatalogList,
}

#[derive(Debug, Deserialize)]
pub struct RawCatalogList {
    pub pages: usize,
    pub list: Vec<RawCourse>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawCourse {
    #[serde(rename = "kxh")]
    pub seq: String,
    #[serde(rename = "pylx")]
    pub level: String,
    #[serde(rename = "kcdm")]
    pub code: String,
    #[serde(rename = "kcmc")]
    pub name: String,
    #[serde(rename = "xf")]
    pub credits: String,
    #[serde(rename = "kclbmc")]
    pub category: String,
    #[serde(rename = "kcxzmc")]
    pub nature: Option<String>,
    #[serde(rename = "kkyxmc")]
    pub department: String,
    #[serde(rename = "kcid")]
    pub course_id: String,
    #[serde(rename = "dgjsmc")]
    pub teacher: Option<String>,
    #[serde(rename = "pkjgmx")]
    pub slots: Option<String>,
    #[serde(rename = "skyymc")]
    pub language: Option<String>,
    #[serde(rename = "mxdx")]
    pub allowed: Option<String>,
    #[serde(rename = "jzdx")]
    pub denied: Option<String>,
    #[serde(rename = "kcxx")]
    pub info: Option<String>,
    #[serde(rename = "id")]
    pub id: String,
    #[serde(flatten)]
    pub counts: EnrollmentCounts,
    #[serde(rename = "bz")]
    pub note: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/EnrollmentCounts.ts")]
pub struct EnrollmentCounts {
    #[serde(rename(deserialize = "bksyxrs"))]
    pub undergraduate_number: Option<String>,
    #[serde(rename(deserialize = "bksyxrlrs"))]
    pub undergraduate_capacity_number: Option<String>,
    #[serde(rename(deserialize = "yjsyxrs"))]
    pub graduate_number: Option<String>,
    #[serde(rename(deserialize = "yjsyxrlrs"))]
    pub graduate_capacity_number: Option<String>,
    #[serde(rename(deserialize = "nansyxrs"))]
    pub male_number: Option<String>,
    #[serde(rename(deserialize = "nansyxrlrs"))]
    pub male_capacity_number: Option<String>,
    #[serde(rename(deserialize = "nvsyxrs"))]
    pub female_number: Option<String>,
    #[serde(rename(deserialize = "nvsyxrlrs"))]
    pub female_capacity_number: Option<String>,
    #[serde(rename(deserialize = "bksrl"))]
    pub undergraduate_capacity: Option<String>,
    #[serde(rename(deserialize = "yjsrl"))]
    pub graduate_capacity: Option<String>,
    #[serde(rename(deserialize = "jszws"))]
    pub seats: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Leaf {
    #[serde(rename = "kzdm")]
    pub group_code: String,
    #[serde(rename = "kcdm")]
    pub code: String,
    #[serde(rename = "kcmc")]
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct Node {
    #[serde(rename = "kzdm")]
    pub group_code: String,
    #[serde(rename = "yqzkzs")]
    pub relation: Option<String>,
    #[serde(rename = "sffkz")]
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Eq, Hash)]
#[ts(export, export_to = "../../frontend/src/bindings/Slot.ts")]
pub struct Slot {
    pub day: i32,
    pub room: String,
    pub weeks: Vec<i32>,
    pub period: (i32, i32),
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/Group.ts")]
pub struct Group {
    pub id: String,
    pub seq: String,
    pub teacher: Option<String>,
    pub counts: EnrollmentCounts,
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/Class.ts")]
pub struct Class {
    pub restricted: Option<bool>,
    pub department: String,
    pub seq: String,
    pub teacher: Option<String>,
    pub language: Option<String>,
    pub allowed: Option<String>,
    pub denied: Option<String>,
    pub info: Option<String>,
    pub note: Option<String>,
    pub slots: Vec<Slot>,
    pub groups: Vec<Group>,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS, Eq, PartialEq, Hash, PartialOrd, Ord)]
#[ts(export, export_to = "../../frontend/src/bindings/Dependency.ts")]
pub struct Dependency {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/Course.ts")]
pub struct Course {
    pub era: String,
    pub code: String,
    pub name: String,
    pub credits: String,
    pub category: String,
    pub nature: Option<String>,
    pub department: String,
    pub dependencies: Option<Vec<Vec<Dependency>>>,
    pub classes: Vec<Class>,
    pub id: String,
}

#[derive(Clone, Serialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/CatalogResponse.ts")]
pub struct CatalogResponse {
    pub courses: Vec<Course>,
    pub omitted: usize,
}

#[derive(Deserialize)]
pub struct DependencyRequest {
    pub semester: String,
    pub id: String,
}
