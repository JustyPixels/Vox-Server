use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;
use vox_protocol::{GenericMessageResponse, SessionSummary};

use crate::{auth::extractor::AuthenticatedUser, error::AppError, state::ServerState};

#[derive(sqlx::FromRow)]
struct SessionRow {
    id: Uuid,
    device_name: String,
    ip_prefix: Option<String>,
    created_at: OffsetDateTime,
    last_used_at: OffsetDateTime,
    expires_at: OffsetDateTime,
}

fn fmt_ts(ts: OffsetDateTime) -> String {
    ts.format(&Rfc3339)
        .unwrap_or_else(|_| String::from("1970-01-01T00:00:00Z"))
}

pub async fn list_sessions(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
) -> Result<Json<Vec<SessionSummary>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let rows: Vec<SessionRow> = sqlx::query_as(
        r#"
        SELECT id, device_name, ip_prefix, created_at, last_used_at, expires_at
        FROM sessions
        WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > NOW()
        ORDER BY last_used_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(pool)
    .await?;

    let summaries = rows
        .into_iter()
        .map(|row| SessionSummary {
            id: row.id,
            device_name: row.device_name,
            ip_prefix: row.ip_prefix,
            created_at: fmt_ts(row.created_at),
            last_used_at: fmt_ts(row.last_used_at),
            expires_at: fmt_ts(row.expires_at),
            is_current: row.id == auth.session_id,
        })
        .collect();

    Ok(Json(summaries))
}

pub async fn revoke_session(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(session_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let result = sqlx::query(
        r#"
        UPDATE sessions
        SET revoked_at = NOW()
        WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL
        "#,
    )
    .bind(session_id)
    .bind(auth.user_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }

    Ok(StatusCode::NO_CONTENT)
}

pub async fn revoke_other_sessions(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
) -> Result<Json<GenericMessageResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let result = sqlx::query(
        r#"
        UPDATE sessions
        SET revoked_at = NOW()
        WHERE user_id = $1 AND id <> $2 AND revoked_at IS NULL
        "#,
    )
    .bind(auth.user_id)
    .bind(auth.session_id)
    .execute(pool)
    .await?;

    Ok(Json(GenericMessageResponse {
        message: format!(
            "Revoked {} other active session(s).",
            result.rows_affected()
        ),
    }))
}
