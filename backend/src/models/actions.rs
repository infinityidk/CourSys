use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct SelectRequest {
    pub id: String,
    pub coin: i32,
    pub semester: String,
}

#[derive(Debug, Deserialize)]
pub struct QuitRequest {
    pub id: String,
    pub level: String,
    pub semester: String,
}

#[derive(Debug, Deserialize)]
pub struct ModifyRequest {
    pub id: String,
    pub coin: i32,
    pub level: String,
    pub semester: String,
}
