use std::sync::Arc;

use axum::{Json, extract::State, http::StatusCode};
use sqlx::{FromRow, PgPool};
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;
use vox_protocol::{DmThreadDto, GatewayServerEvent, OpenDmRequest, new_id};

use crate::{
    auth::extractor::AuthenticatedUser, error::AppError, routes::users::resolve_user_id_by_handle,
    state::ServerState,
};

#[derive(Debug, FromRow)]
struct DmRow {
    channel_id: Uuid,
    peer_user_id: Uuid,
    peer_username: String,
    peer_tag: String,
    peer_display_name: String,
    peer_avatar_key: Option<String>,
    peer_banner_key: Option<String>,
    peer_bio: Option<String>,
    peer_status: String,
    last_message_id: Option<Uuid>,
    last_message_preview: Option<String>,
    last_message_at: Option<time::OffsetDateTime>,
    unread_count: i64,
}

async fn load_dm_thread(
    pool: &PgPool,
    channel_id: Uuid,
    viewer_id: Uuid,
) -> Result<DmThreadDto, AppError> {
    let row = sqlx::query_as::<_, DmRow>(
        "SELECT
            c.id AS channel_id,
            u.id AS peer_user_id,
            u.username AS peer_username,
            u.tag AS peer_tag,
            u.display_name AS peer_display_name,
            u.avatar_key AS peer_avatar_key,
            u.banner_key AS peer_banner_key,
            u.bio AS peer_bio,
            u.status AS peer_status,
            lm.id AS last_message_id,
            LEFT(lm.content, 120) AS last_message_preview,
            lm.created_at AS last_message_at,
            (
                SELECT COUNT(*)
                FROM messages m
                WHERE m.channel_id = c.id
                  AND m.deleted_at IS NULL
                  AND m.author_id <> $2
                  AND m.id > COALESCE(rs.last_read_msg_id, '00000000-0000-0000-0000-000000000000'::uuid)
            ) AS unread_count
         FROM channels c
         JOIN dm_participants p_peer
           ON p_peer.channel_id = c.id AND p_peer.user_id <> $2
         JOIN users u
           ON u.id = p_peer.user_id
         LEFT JOIN read_states rs
           ON rs.channel_id = c.id AND rs.user_id = $2
         LEFT JOIN LATERAL (
            SELECT m.id, m.content, m.created_at
            FROM messages m
            WHERE m.channel_id = c.id AND m.deleted_at IS NULL
            ORDER BY m.id DESC
            LIMIT 1
         ) lm ON TRUE
         WHERE c.id = $1",
    )
    .bind(channel_id)
    .bind(viewer_id)
    .fetch_optional(pool)
    .await?
    .ok_or(AppError::NotFound)?;

    Ok(DmThreadDto {
        channel_id: row.channel_id,
        peer_user_id: row.peer_user_id,
        peer_username: row.peer_username,
        peer_tag: row.peer_tag,
        peer_display_name: row.peer_display_name,
        peer_avatar_key: row.peer_avatar_key,
        peer_banner_key: row.peer_banner_key,
        peer_bio: row.peer_bio,
        peer_status: row.peer_status,
        last_message_id: row.last_message_id,
        last_message_preview: row.last_message_preview,
        last_message_at: row.last_message_at.and_then(|t| t.format(&Rfc3339).ok()),
        unread_count: row.unread_count,
    })
}

pub async fn list_dms(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
) -> Result<Json<Vec<DmThreadDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database is not configured")))?;

    let rows = sqlx::query_as::<_, DmRow>(
        "SELECT
            c.id AS channel_id,
            u.id AS peer_user_id,
            u.username AS peer_username,
            u.tag AS peer_tag,
            u.display_name AS peer_display_name,
            u.avatar_key AS peer_avatar_key,
            u.banner_key AS peer_banner_key,
            u.bio AS peer_bio,
            u.status AS peer_status,
            lm.id AS last_message_id,
            LEFT(lm.content, 120) AS last_message_preview,
            lm.created_at AS last_message_at,
            (
                SELECT COUNT(*)
                FROM messages m
                WHERE m.channel_id = c.id
                  AND m.deleted_at IS NULL
                  AND m.author_id <> $1
                  AND m.id > COALESCE(rs.last_read_msg_id, '00000000-0000-0000-0000-000000000000'::uuid)
            ) AS unread_count
         FROM channels c
         JOIN dm_participants p_me
           ON p_me.channel_id = c.id AND p_me.user_id = $1
         JOIN dm_participants p_peer
           ON p_peer.channel_id = c.id AND p_peer.user_id <> $1
         JOIN users u
           ON u.id = p_peer.user_id
         LEFT JOIN read_states rs
           ON rs.channel_id = c.id AND rs.user_id = $1
         LEFT JOIN LATERAL (
            SELECT m.id, m.content, m.created_at
            FROM messages m
            WHERE m.channel_id = c.id AND m.deleted_at IS NULL
            ORDER BY m.id DESC
            LIMIT 1
         ) lm ON TRUE
         WHERE c.kind = 'dm'
         ORDER BY COALESCE(lm.id, c.id) DESC",
    )
    .bind(user.user_id)
    .fetch_all(pool)
    .await?;

    let mut threads: Vec<DmThreadDto> = rows
        .into_iter()
        .map(|row| DmThreadDto {
            channel_id: row.channel_id,
            peer_user_id: row.peer_user_id,
            peer_username: row.peer_username,
            peer_tag: row.peer_tag,
            peer_display_name: row.peer_display_name,
            peer_avatar_key: row.peer_avatar_key,
            peer_banner_key: row.peer_banner_key,
            peer_bio: row.peer_bio,
            peer_status: row.peer_status,
            last_message_id: row.last_message_id,
            last_message_preview: row.last_message_preview,
            last_message_at: row.last_message_at.and_then(|t| t.format(&Rfc3339).ok()),
            unread_count: row.unread_count,
        })
        .collect();

    let peer_ids: Vec<Uuid> = threads.iter().map(|t| t.peer_user_id).collect();
    let live_statuses = state.gateway.effective_statuses(&peer_ids).await;
    for thread in &mut threads {
        if let Some(status) = live_statuses.get(&thread.peer_user_id) {
            thread.peer_status = status.clone();
        }
    }

    Ok(Json(threads))
}

pub async fn open_dm(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
    Json(payload): Json<OpenDmRequest>,
) -> Result<(StatusCode, Json<DmThreadDto>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database is not configured")))?;

    let target_user_id: Uuid = match (payload.target_user_id, payload.target_username.as_deref()) {
        (Some(id), _) => sqlx::query_scalar::<_, Uuid>("SELECT id FROM users WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await?
            .ok_or(AppError::NotFound)?,
        (None, Some(username)) => resolve_user_id_by_handle(pool, username).await?,
        (None, None) => {
            return Err(AppError::Validation(String::from(
                "target_user_id or target_username is required.",
            )));
        }
    };

    if target_user_id == user.user_id {
        return Err(AppError::Validation(String::from(
            "Cannot open a direct message with yourself.",
        )));
    }

    let is_blocked: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM user_blocks
            WHERE (blocker_id = $1 AND blocked_id = $2)
               OR (blocker_id = $2 AND blocked_id = $1)
        )",
    )
    .bind(user.user_id)
    .bind(target_user_id)
    .fetch_one(pool)
    .await?;

    if is_blocked {
        return Err(AppError::Forbidden(String::from(
            "Direct messages are blocked between these users.",
        )));
    }

    let existing_channel_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT c.id
         FROM channels c
         JOIN dm_participants p1 ON p1.channel_id = c.id AND p1.user_id = $1
         JOIN dm_participants p2 ON p2.channel_id = c.id AND p2.user_id = $2
         WHERE c.kind = 'dm'
         LIMIT 1",
    )
    .bind(user.user_id)
    .bind(target_user_id)
    .fetch_optional(pool)
    .await?;

    if let Some(channel_id) = existing_channel_id {
        let mut dto = load_dm_thread(pool, channel_id, user.user_id).await?;
        dto.peer_status = state.gateway.effective_status(dto.peer_user_id).await;
        return Ok((StatusCode::OK, Json(dto)));
    }

    let channel_id = new_id();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO channels (id, community_id, name, topic, kind, position)
         VALUES ($1, NULL, $2, NULL, 'dm', 0)",
    )
    .bind(channel_id)
    .bind(format!("dm-{channel_id}"))
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO dm_participants (channel_id, user_id)
         VALUES ($1, $2), ($1, $3)",
    )
    .bind(channel_id)
    .bind(user.user_id)
    .bind(target_user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let mut caller_dto = load_dm_thread(pool, channel_id, user.user_id).await?;
    caller_dto.peer_status = state
        .gateway
        .effective_status(caller_dto.peer_user_id)
        .await;
    if let Ok(mut peer_dto) = load_dm_thread(pool, channel_id, target_user_id).await {
        peer_dto.peer_status = state.gateway.effective_status(peer_dto.peer_user_id).await;
        state
            .gateway
            .publish_to_users(
                &[target_user_id],
                GatewayServerEvent::DmCreate(Box::new(peer_dto)),
            )
            .await;
    }

    Ok((StatusCode::CREATED, Json(caller_dto)))
}
