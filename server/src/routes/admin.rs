use std::sync::Arc;

use axum::{Json, extract::State};
use vox_protocol::{SmtpTestRequest, SmtpTestResponse, validation::normalize_email};

use crate::{auth::extractor::AuthenticatedUser, error::AppError, state::ServerState};

pub async fn test_smtp(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Json(payload): Json<SmtpTestRequest>,
) -> Result<Json<SmtpTestResponse>, AppError> {
    if !auth.is_server_admin {
        return Err(AppError::Forbidden(String::from(
            "Server administrator privileges are required.",
        )));
    }

    let recipient = normalize_email(&payload.recipient_email)
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let message = state.email.test_connection(&recipient).await?;

    Ok(Json(SmtpTestResponse {
        success: true,
        message,
    }))
}
