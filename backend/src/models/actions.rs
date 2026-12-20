use serde::Deserialize;

#[derive(Deserialize)]
pub struct EnrollmentRequest {
    pub id: String,
    pub semester: String,
    pub level: Option<String>,
    pub coin: Option<u32>,
    pub method: Option<String>,
}
