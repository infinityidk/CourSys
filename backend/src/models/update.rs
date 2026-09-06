use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct UpdateRequest {
    pub id: String,
}
