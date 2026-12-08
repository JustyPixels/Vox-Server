use axum::{
    Json,
    http::{HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::json;
use thiserror::Error;
use vox_protocol::{ApiErrorCode, ApiErrorEnvelope, new_id};

#[derive(Debug, Error)]
pub enum AppError {
    #[error("resource not found")]
    NotFound,
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("validation error: {0}")]
    Validation(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("email address is not verified")]
    EmailNotVerified,
    #[error("invalid or expired verification code: {0}")]
    InvalidCode(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("rate limit exceeded (retry after {retry_after_secs}s)")]
    RateLimited { retry_after_secs: u64 },
    #[error("payload too large: {0}")]
    PayloadTooLarge(String),
    #[error("unsupported media type: {0}")]
    UnsupportedMediaType(String),
    #[error("service unavailable: {0}")]
    ServiceUnavailable(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("internal server error: {0}")]
    Internal(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let request_id = new_id();
        let mut retry_after: Option<u64> = None;
        let mut details: Option<serde_json::Value> = None;

        let (status, code, message) = match &self {
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                ApiErrorCode::NotFound,
                String::from("The requested resource was not found."),
            ),
            Self::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                msg.clone(),
            ),
            Self::Validation(msg) => (
                StatusCode::BAD_REQUEST,
                ApiErrorCode::ValidationError,
                msg.clone(),
            ),
            Self::Unauthorized(msg) => (
                StatusCode::UNAUTHORIZED,
                ApiErrorCode::Unauthorized,
                msg.clone(),
            ),
            Self::InvalidCredentials => (
                StatusCode::UNAUTHORIZED,
                ApiErrorCode::InvalidCredentials,
                String::from("Invalid email or password."),
            ),
            Self::EmailNotVerified => (
                StatusCode::FORBIDDEN,
                ApiErrorCode::EmailNotVerified,
                String::from("Please verify your email address before logging in."),
            ),
            Self::InvalidCode(msg) => (
                StatusCode::BAD_REQUEST,
                ApiErrorCode::InvalidCode,
                msg.clone(),
            ),
            Self::Forbidden(msg) => (StatusCode::FORBIDDEN, ApiErrorCode::Forbidden, msg.clone()),
            Self::Conflict(msg) => (StatusCode::CONFLICT, ApiErrorCode::Conflict, msg.clone()),
            Self::RateLimited { retry_after_secs } => {
                retry_after = Some(*retry_after_secs);
                details = Some(json!({ "retry_after_seconds": retry_after_secs }));
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    ApiErrorCode::RateLimitExceeded,
                    format!("Too many requests. Please try again in {retry_after_secs} seconds."),
                )
            }
            Self::PayloadTooLarge(msg) => (
                StatusCode::PAYLOAD_TOO_LARGE,
                ApiErrorCode::PayloadTooLarge,
                msg.clone(),
            ),
            Self::UnsupportedMediaType(msg) => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                ApiErrorCode::UnsupportedMediaType,
                msg.clone(),
            ),
            Self::ServiceUnavailable(msg) => (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiErrorCode::ServiceUnavailable,
                msg.clone(),
            ),
            Self::Database(err) => {
                tracing::error!(%request_id, ?err, "database error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiErrorCode::InternalError,
                    String::from("An internal database error occurred."),
                )
            }
            Self::Internal(err) => {
                tracing::error!(%request_id, %err, "internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiErrorCode::InternalError,
                    String::from("An internal server error occurred."),
                )
            }
        };

        let mut response = (
            status,
            Json(ApiErrorEnvelope::new(code, message, details, request_id)),
        )
            .into_response();

        if let Some(secs) = retry_after
            && let Ok(val) = HeaderValue::from_str(&secs.to_string())
        {
            response.headers_mut().insert("retry-after", val);
        }

        response
    }
}
