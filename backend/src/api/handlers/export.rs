use crate::api::{error::AppError, extractor::AuthSession};
use axum::{Json, http::StatusCode};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ExportImageRequest {
    data: String,
    filename: String,
}

pub(super) async fn save(
    filename: &str,
    extension: &str,
    bytes: Vec<u8>,
) -> Result<StatusCode, AppError> {
    let file = rfd::AsyncFileDialog::new()
        .set_file_name(filename)
        .add_filter(extension.to_uppercase(), &[extension])
        .save_file()
        .await;
    let Some(file) = file else {
        return Ok(StatusCode::NO_CONTENT);
    };
    tokio::fs::write(file.path(), bytes)
        .await
        .map_err(|error| {
            tracing::error!(%error, "Failed to save file");
            AppError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "保存失败，请检查目标文件夹的写入权限和可用空间",
            )
        })?;
    Ok(StatusCode::OK)
}

pub async fn export_planner_handler(
    _auth: AuthSession,
    Json(payload): Json<serde_json::Value>,
) -> Result<StatusCode, AppError> {
    let filename = format!("planner-{}.json", chrono::Utc::now().format("%Y-%m-%d"));
    save(&filename, "json", serde_json::to_vec_pretty(&payload)?).await
}

pub async fn export_image_handler(
    _auth: AuthSession,
    Json(payload): Json<ExportImageRequest>,
) -> Result<StatusCode, AppError> {
    if !payload.filename.ends_with(".png") || payload.filename.contains(['/', '\\', '\0']) {
        return Err(AppError::bad_request("课表文件名有误"));
    }
    let bytes = payload
        .data
        .strip_prefix("data:image/png;base64,")
        .and_then(|data| STANDARD.decode(data).ok())
        .filter(|bytes| bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
        .ok_or_else(|| AppError::bad_request("无法生成课表图片"))?;
    save(&payload.filename, "png", bytes).await
}
