use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Deserialize, Serialize, TS)]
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
