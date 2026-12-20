use crate::api::{error::AppError, extractor::AuthSession};
use axum::{Json, http::StatusCode};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
};
use tokio::fs;
use ts_rs::TS;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, Serialize, TS, PartialEq, Eq)]
#[ts(export, export_to = "../../frontend/src/bindings/TeacherMark.ts")]
pub struct TeacherMark {
    code: String,
    name: String,
    teacher: String,
}

#[derive(Deserialize)]
pub struct MarkChange {
    #[serde(flatten)]
    course: TeacherMark,
    marked: bool,
}

pub fn account_key(username: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(username.trim().to_lowercase().as_bytes()))
}

fn path(account: &str) -> Result<PathBuf, AppError> {
    let home = dirs::data_local_dir()
        .ok_or_else(|| AppError::new(StatusCode::INTERNAL_SERVER_ERROR, "无法访问本地标记"))?;
    Ok(home
        .join("CourSys")
        .join("marks")
        .join(format!("{account}.json")))
}

async fn load(path: &Path) -> io::Result<Vec<TeacherMark>> {
    match fs::read(path).await {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
}

async fn change(path: &Path, change: MarkChange) -> io::Result<Vec<TeacherMark>> {
    let mut marks = load(path).await?;
    let item = change.course;
    marks.retain(|m| m.code != item.code || m.teacher != item.teacher);
    if change.marked {
        marks.push(item);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).await?;
    }
    let tmp = path.with_extension(Uuid::new_v4().to_string());
    fs::write(&tmp, serde_json::to_vec(&marks)?).await?;
    if let Err(err) = fs::rename(&tmp, path).await {
        let _ = fs::remove_file(&tmp).await;
        return Err(err);
    }
    Ok(marks)
}

pub async fn marks(AuthSession(session): AuthSession) -> Result<Json<Vec<TeacherMark>>, AppError> {
    load(&path(&session.account)?)
        .await
        .map(Json)
        .map_err(|_| AppError::new(StatusCode::INTERNAL_SERVER_ERROR, "无法读取课程标记"))
}

pub async fn mark(
    AuthSession(session): AuthSession,
    Json(input): Json<MarkChange>,
) -> Result<Json<Vec<TeacherMark>>, AppError> {
    if [
        &input.course.code,
        &input.course.teacher,
        &input.course.name,
    ]
    .into_iter()
    .any(|s| s.trim().is_empty() || s.len() > 512)
    {
        return Err(AppError::bad_request("课程或教师信息不完整"));
    }
    let _guard = session.marks.lock().await;
    change(&path(&session.account)?, input)
        .await
        .map(Json)
        .map_err(|_| AppError::new(StatusCode::INTERNAL_SERVER_ERROR, "无法保存课程标记"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn marks_persist_by_account_course_and_teacher() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let path = dir.join(account_key("student-a"));
        let other = dir.join(account_key("student-b"));
        assert!(!path.exists());
        assert!(load(&path).await.unwrap().is_empty());
        assert!(!dir.exists());
        let update = |code: &str, teacher: &str, marked| MarkChange {
            course: TeacherMark {
                code: code.to_owned(),
                teacher: teacher.to_owned(),
                name: "同名课程".into(),
            },
            marked,
        };
        for (code, teacher) in [
            ("CS101", "陈"),
            ("CS101", "陈"),
            ("CS101", "李"),
            ("CS102", "陈"),
        ] {
            change(&path, update(code, teacher, true)).await.unwrap();
        }
        assert_eq!(load(&path).await.unwrap().len(), 3);
        assert!(load(&other).await.unwrap().is_empty());
        change(&path, update("CS101", "陈", false)).await.unwrap();
        let rest = load(&path).await.unwrap();
        assert_eq!(
            rest,
            vec![
                update("CS101", "李", true).course,
                update("CS102", "陈", true).course
            ]
        );
        fs::write(&path, b"malformed").await.unwrap();
        assert!(change(&path, update("CS203", "高", true)).await.is_err());
        assert_eq!(fs::read(&path).await.unwrap(), b"malformed");
        fs::remove_file(path).await.unwrap();
        fs::remove_dir(dir).await.unwrap();
    }
}
