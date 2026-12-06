use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ApiErrorCode {
    BadRequest,
    ValidationError,
    Unauthorized,
    InvalidCredentials,
    EmailNotVerified,
    InvalidCode,
    Forbidden,
    NotFound,
    Conflict,
    RateLimitExceeded,
    PayloadTooLarge,
    UnsupportedMediaType,
    ServiceUnavailable,
    InternalError,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub code: ApiErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
    pub request_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiErrorEnvelope {
    pub error: ApiErrorBody,
}

impl ApiErrorEnvelope {
    #[must_use]
    pub fn new(
        code: ApiErrorCode,
        message: impl Into<String>,
        details: Option<serde_json::Value>,
        request_id: Uuid,
    ) -> Self {
        Self {
            error: ApiErrorBody {
                code,
                message: message.into(),
                details,
                request_id,
            },
        }
    }
}
