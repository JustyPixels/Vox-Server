use std::sync::Arc;

use axum::{Json, extract::State};
use uuid::Uuid;
use vox_protocol::{
    NotificationPreferencesDto, UpdateProfileRequest, UserProfile,
    validation::{validate_display_name, validate_status},
};

use crate::{auth::extractor::AuthenticatedUser, error::AppError, state::ServerState};

#[derive(sqlx::FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub display_name: String,
    pub avatar_key: Option<String>,
    pub email_verified: bool,
    pub status: String,
    pub custom_status: Option<String>,
    pub is_server_admin: bool,
}

impl From<UserRow> for UserProfile {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            email: row.email,
            username: row.username,
            display_name: row.display_name,
            avatar_key: row.avatar_key,
            email_verified: row.email_verified,
            status: row.status,
            custom_status: row.custom_status,
            is_server_admin: row.is_server_admin,
        }
    }
}

pub async fn get_me(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
) -> Result<Json<UserProfile>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let row: UserRow = sqlx::query_as(
        r#"
        SELECT id, email, username, display_name, avatar_key, email_verified, status, custom_status, is_server_admin
        FROM users
        WHERE id = $1
        "#,
    )
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(row.into()))
}

pub async fn update_me(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Json(payload): Json<UpdateProfileRequest>,
) -> Result<Json<UserProfile>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let display_name = match payload.display_name {
        Some(raw) => {
            Some(validate_display_name(&raw).map_err(|e| AppError::Validation(e.to_string()))?)
        }
        None => None,
    };

    let status = match payload.status {
        Some(raw) => Some(validate_status(&raw).map_err(|e| AppError::Validation(e.to_string()))?),
        None => None,
    };

    let custom_status = payload.custom_status.map(|s| {
        let trimmed = s.trim();
        trimmed.chars().take(128).collect::<String>()
    });

    let row: UserRow = sqlx::query_as(
        r#"
        UPDATE users
        SET
            display_name = COALESCE($2, display_name),
            status = COALESCE($3, status),
            custom_status = CASE WHEN $4 THEN $5 ELSE custom_status END,
            updated_at = NOW()
        WHERE id = $1
        RETURNING id, email, username, display_name, avatar_key, email_verified, status, custom_status, is_server_admin
        "#,
    )
    .bind(auth.user_id)
    .bind(display_name)
    .bind(status)
    .bind(custom_status.is_some())
    .bind(custom_status.filter(|s| !s.is_empty()))
    .fetch_one(pool)
    .await?;

    state
        .gateway
        .set_user_presence(
            pool,
            auth.user_id,
            row.status.clone(),
            row.custom_status.clone(),
        )
        .await;

    Ok(Json(row.into()))
}

#[derive(sqlx::FromRow)]
struct NotificationPrefsRow {
    desktop_notifications: bool,
    notification_sounds: bool,
    show_message_previews: bool,
    mentions_only: bool,
    muted_community_ids: Vec<Uuid>,
    muted_channel_ids: Vec<Uuid>,
}

impl From<NotificationPrefsRow> for NotificationPreferencesDto {
    fn from(r: NotificationPrefsRow) -> Self {
        Self {
            desktop_notifications: r.desktop_notifications,
            notification_sounds: r.notification_sounds,
            show_message_previews: r.show_message_previews,
            mentions_only: r.mentions_only,
            muted_community_ids: r.muted_community_ids,
            muted_channel_ids: r.muted_channel_ids,
        }
    }
}

pub async fn get_notification_preferences(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
) -> Result<Json<NotificationPreferencesDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let row: Option<NotificationPrefsRow> = sqlx::query_as(
        "SELECT desktop_notifications, notification_sounds, show_message_previews, mentions_only, muted_community_ids, muted_channel_ids
         FROM user_notification_preferences
         WHERE user_id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(pool)
    .await?;

    Ok(Json(row.map(Into::into).unwrap_or_default()))
}

pub async fn update_notification_preferences(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Json(payload): Json<NotificationPreferencesDto>,
) -> Result<Json<NotificationPreferencesDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    if payload.muted_community_ids.len() > 200 || payload.muted_channel_ids.len() > 500 {
        return Err(AppError::Validation(String::from(
            "Too many muted community or channel entries.",
        )));
    }

    let row: NotificationPrefsRow = sqlx::query_as(
        "INSERT INTO user_notification_preferences (
            user_id, desktop_notifications, notification_sounds, show_message_previews,
            mentions_only, muted_community_ids, muted_channel_ids, updated_at
         )
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
         ON CONFLICT (user_id) DO UPDATE SET
            desktop_notifications = EXCLUDED.desktop_notifications,
            notification_sounds = EXCLUDED.notification_sounds,
            show_message_previews = EXCLUDED.show_message_previews,
            mentions_only = EXCLUDED.mentions_only,
            muted_community_ids = EXCLUDED.muted_community_ids,
            muted_channel_ids = EXCLUDED.muted_channel_ids,
            updated_at = NOW()
         RETURNING desktop_notifications, notification_sounds, show_message_previews, mentions_only, muted_community_ids, muted_channel_ids",
    )
    .bind(auth.user_id)
    .bind(payload.desktop_notifications)
    .bind(payload.notification_sounds)
    .bind(payload.show_message_previews)
    .bind(payload.mentions_only)
    .bind(&payload.muted_community_ids)
    .bind(&payload.muted_channel_ids)
    .fetch_one(pool)
    .await?;

    Ok(Json(row.into()))
}
