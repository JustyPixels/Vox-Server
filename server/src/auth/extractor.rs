use std::sync::Arc;

use axum::{extract::FromRequestParts, http::request::Parts};
use uuid::Uuid;

use crate::{error::AppError, state::ServerState};

#[derive(Debug, Clone)]
pub struct AuthenticatedUser {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub is_server_admin: bool,
}

impl FromRequestParts<Arc<ServerState>> for AuthenticatedUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<ServerState>,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized(String::from("Missing Authorization header.")))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .or_else(|| auth_header.strip_prefix("bearer "))
            .ok_or_else(|| {
                AppError::Unauthorized(String::from("Expected Bearer authorization scheme."))
            })?;

        let claims = state.jwt.verify(token)?;
        let pool = state
            .db
            .as_ref()
            .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

        let active_session: Option<(Uuid, bool)> = sqlx::query_as(
            r#"
            SELECT s.id, u.is_server_admin
            FROM sessions s
            JOIN users u ON u.id = s.user_id
            WHERE s.id = $1
              AND s.user_id = $2
              AND s.revoked_at IS NULL
              AND s.expires_at > NOW()
              AND u.email_verified = TRUE
            "#,
        )
        .bind(claims.sid)
        .bind(claims.sub)
        .fetch_optional(pool)
        .await?;

        let Some((session_id, is_server_admin)) = active_session else {
            return Err(AppError::Unauthorized(String::from(
                "Session has expired or been revoked.",
            )));
        };

        Ok(Self {
            user_id: claims.sub,
            session_id,
            is_server_admin,
        })
    }
}
