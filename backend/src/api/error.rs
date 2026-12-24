use crate::utils::tis::TisError;
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub struct AppError {
    status: StatusCode,
    pub(crate) message: String,
    pub(crate) retry_after_seconds: Option<u64>,
}

impl AppError {
    pub fn new(status: StatusCode, message: impl ToString) -> Self {
        Self {
            status,
            message: message.to_string(),
            retry_after_seconds: None,
        }
    }

    pub fn bad_request(message: &str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub fn rate_limited(message: &str, wait: u64) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            message: message.into(),
            retry_after_seconds: Some(wait),
        }
    }

    pub fn expired() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "登录已过期，请重新登录")
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({"message": self.message})),
        )
            .into_response()
    }
}

impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(err: E) -> Self {
        let err = err.into();
        match err.downcast_ref::<TisError>() {
            Some(TisError::Expired) => Self::expired(),
            Some(TisError::InvalidLogin) => {
                Self::new(StatusCode::UNAUTHORIZED, "账号或密码错误，请检查后重试")
            }
            Some(TisError::LoginChallenge) => Self::new(
                StatusCode::FORBIDDEN,
                "认证未完成，请先通过学校 TIS 检查账号状态",
            ),
            Some(TisError::InvalidResponse) => Self::new(
                StatusCode::BAD_GATEWAY,
                "TIS 返回的数据格式异常，请稍后重试",
            ),
            Some(TisError::Unavailable) => {
                Self::new(StatusCode::BAD_GATEWAY, "TIS 暂时无法响应，请稍后重试")
            }
            None => {
                if let Some(network) = err.downcast_ref::<reqwest::Error>() {
                    return if network.is_timeout() {
                        Self::new(StatusCode::GATEWAY_TIMEOUT, "连接 TIS 超时，请稍后重试")
                    } else {
                        Self::new(StatusCode::BAD_GATEWAY, "无法连接 TIS，请检查网络连接")
                    };
                }
                tracing::error!(error = %err, "Request failed");
                Self::new(StatusCode::INTERNAL_SERVER_ERROR, "操作失败，请稍后重试")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_and_auth_failures_have_distinct_statuses() {
        assert_eq!(
            AppError::from(TisError::Expired).status,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            AppError::from(TisError::InvalidResponse).status,
            StatusCode::BAD_GATEWAY
        );
        assert_eq!(
            AppError::from(TisError::Unavailable).status,
            StatusCode::BAD_GATEWAY
        );
        assert_ne!(
            AppError::from(TisError::InvalidLogin).message,
            AppError::expired().message
        );
    }
}
