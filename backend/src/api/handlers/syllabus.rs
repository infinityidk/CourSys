use crate::{
    api::{error::AppError, extractor::AuthSession, handlers::export::save},
    utils::tis::{TisClient, body_is_login_page},
};
use axum::{
    body::Body,
    extract::{Path, Query},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use futures::{StreamExt, stream};
use serde::Deserialize;

pub const MAX_FILE: usize = 32 * 1024 * 1024;

fn missing() -> AppError {
    AppError::new(StatusCode::NOT_FOUND, "暂无课程大纲")
}

fn too_large() -> AppError {
    AppError::new(StatusCode::PAYLOAD_TOO_LARGE, "大纲超过 32 MB，无法预览")
}

pub async fn syllabus_handler(
    AuthSession(session): AuthSession,
    Path(course_id): Path<String>,
) -> Result<Response, AppError> {
    let response = session
        .tis
        .send(session.tis.get("/kck/kcxxwh/downFj").query(&[
            ("fjflag", "zwfj"),
            ("kcid", &course_id),
            ("downFlag", ""),
        ]))
        .await?;
    stream_syllabus(&session.tis, response).await
}

// TIS serves both PDF and binary Word files as multipart/form-data, often
// without a boundary. Inspect the actual bytes and keep streaming the file.
async fn stream_syllabus(
    tis: &TisClient,
    mut response: reqwest::Response,
) -> Result<Response, AppError> {
    match response.status() {
        StatusCode::NO_CONTENT | StatusCode::NOT_FOUND => return Err(missing()),
        s if !s.is_success() => {
            return Err(AppError::new(
                StatusCode::BAD_GATEWAY,
                "暂时无法读取课程大纲",
            ));
        }
        _ => {}
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_FILE as u64)
    {
        return Err(too_large());
    }
    let mut prefix = Vec::new();
    while prefix.len() < 8192 {
        let Some(chunk) = response.chunk().await? else {
            break;
        };
        if prefix.len() + chunk.len() > MAX_FILE {
            return Err(too_large());
        }
        prefix.extend_from_slice(&chunk);
    }
    if prefix.is_empty() {
        return Err(missing());
    }
    if looks_like_message(&prefix) {
        if body_is_login_page(&prefix) {
            return Err(tis.expire().into());
        }
        return Err(missing());
    }

    let mut length = prefix.len();
    let rest = response.bytes_stream().map(move |chunk| {
        let chunk = chunk.map_err(std::io::Error::other)?;
        length += chunk.len();
        if length > MAX_FILE {
            return Err(std::io::Error::other("syllabus exceeds limit"));
        }
        Ok(chunk)
    });
    let body = stream::once(async { Ok(Bytes::from(prefix)) }).chain(rest);
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream"),
        (header::CONTENT_DISPOSITION, "attachment"),
        (header::CACHE_CONTROL, "private, no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((headers, Body::from_stream(body)).into_response())
}

fn looks_like_message(bytes: &[u8]) -> bool {
    let text = bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(bytes)
        .trim_ascii_start();
    !text.starts_with(br"{\rtf")
        && (matches!(text.first(), None | Some(b'<' | b'{' | b'['))
            || text.starts_with("暂无".as_bytes()))
}

// Keep legacy Word parsing off both the UI and async I/O threads. Only the
// generated fragment is returned, as plain text for a sandboxed reader.
pub async fn preview_doc(_auth: AuthSession, file: Bytes) -> Result<String, AppError> {
    let fragment = tokio::task::spawn_blocking(move || word_html(&file)).await?;
    fragment
        .ok_or_else(|| AppError::new(StatusCode::UNPROCESSABLE_ENTITY, "无法读取这份 Word 文档"))
}

fn word_html(file: &[u8]) -> Option<String> {
    if !docboss_doc::is_doc(file) {
        return None;
    }
    let doc = docboss_doc::read(file).ok()?;
    let html = docboss_output::to_html(&doc, &Default::default());
    (!html.trim().is_empty()).then_some(html)
}

#[derive(Deserialize)]
pub struct SaveDocument {
    code: String,
    extension: String,
}

pub async fn save_syllabus(
    _auth: AuthSession,
    Query(SaveDocument { code, extension }): Query<SaveDocument>,
    file: Bytes,
) -> Result<StatusCode, AppError> {
    if !matches!(extension.as_str(), "pdf" | "docx" | "doc" | "bin") || file.is_empty() {
        return Err(AppError::bad_request("大纲格式有误"));
    }
    let safe: String = code
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        .take(48)
        .collect();
    save(
        &format!("{safe}课程大纲.{extension}"),
        &extension,
        file.to_vec(),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::to_bytes, http};

    fn upstream(body: impl Into<reqwest::Body>) -> reqwest::Response {
        http::Response::builder()
            .header(header::CONTENT_TYPE, "multipart/form-data;charset=UTF-8")
            .header(
                header::CONTENT_DISPOSITION,
                "attachment;fileName=syllabus.pdf",
            )
            .body(body.into())
            .unwrap()
            .into()
    }

    #[tokio::test]
    async fn mislabeled_tis_attachments_survive_split_headers_and_streaming() {
        let tis = TisClient::new(reqwest::Client::new());
        for signature in [
            b"%PDF-1.7".as_slice(),
            b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1",
            b"PK\x03\x04",
            br"{\rtf1",
        ] {
            let file = [signature, &[42; 20480]].concat();
            // The magic number may span two transport chunks.
            let bytes = Bytes::copy_from_slice(&file);
            let parts = [bytes.slice(..2), bytes.slice(2..8500), bytes.slice(8500..)];
            let stream = stream::iter(parts.into_iter().map(Ok::<_, std::io::Error>));
            let response = stream_syllabus(&tis, upstream(reqwest::Body::wrap_stream(stream)))
                .await
                .unwrap_or_else(IntoResponse::into_response);
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                response.headers()[header::CONTENT_TYPE],
                "application/octet-stream"
            );
            assert_eq!(
                response.headers()[header::CONTENT_DISPOSITION],
                "attachment"
            );
            assert_eq!(
                response.headers()[header::CACHE_CONTROL],
                "private, no-store"
            );
            assert_eq!(
                to_bytes(response.into_body(), MAX_FILE).await.unwrap(),
                file
            );
        }
    }

    #[tokio::test]
    async fn missing_attachments_and_expired_logins_are_distinct() {
        let tis = TisClient::new(reqwest::Client::new());
        for message in ["", "<html>暂无附件</html>", "[]", "暂无文件"] {
            let error = stream_syllabus(&tis, upstream(message)).await.unwrap_err();
            assert_eq!(error.into_response().status(), StatusCode::NOT_FOUND);
            assert!(!tis.is_expired());
        }
        let error = stream_syllabus(&tis, upstream("<form id=\"casLoginForm\"></form>"))
            .await
            .unwrap_err();
        assert_eq!(error.into_response().status(), StatusCode::UNAUTHORIZED);
        assert!(tis.is_expired());
    }

    #[tokio::test]
    async fn size_limit_applies_even_without_content_length() {
        let tis = TisClient::new(reqwest::Client::new());
        let block = Bytes::from(vec![42; 1024 * 1024]);
        let chunks = (0..33).map(move |_| Ok::<_, std::io::Error>(block.clone()));
        let response = stream_syllabus(
            &tis,
            upstream(reqwest::Body::wrap_stream(stream::iter(chunks))),
        )
        .await
        .unwrap_or_else(IntoResponse::into_response);
        let mut stream = response.into_body().into_data_stream();
        let mut bytes = 0;
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(chunk) => bytes += chunk.len(),
                Err(_) => {
                    assert_eq!(bytes, MAX_FILE);
                    return;
                }
            }
        }
        panic!("oversized stream ended without an error");
    }

    #[test]
    fn messages_are_not_documents() {
        for input in [b" \r\n<html>".as_slice(), b"\xef\xbb\xbf{}", b"[]", b""] {
            assert!(looks_like_message(input));
        }
        for input in [b"%PDF-1.7".as_slice(), b"PK\x03\x04", b"\xd0\xcf\x11\xe0"] {
            assert!(!looks_like_message(input));
        }
    }

    #[test]
    fn malformed_word_files_do_not_produce_html() {
        assert!(word_html(b"PK\x03\x04").is_none());
        assert!(word_html(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1").is_none());
    }
}
