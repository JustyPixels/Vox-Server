use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use uuid::Uuid;
use vox_protocol::{
    ChannelDto, ChannelOverwriteRequest, ChannelPermissionsResponse, CreateChannelRequest,
    Permissions, UpdateChannelRequest, new_id,
    validation::{validate_channel_kind, validate_channel_name},
};

use crate::{
    auth::extractor::AuthenticatedUser,
    error::AppError,
    rbac::{
        evaluate_channel_permissions, evaluate_community_permissions, record_audit_log,
        require_channel_permission, require_community_permission,
    },
    state::ServerState,
};

#[derive(sqlx::FromRow)]
struct ChannelRow {
    id: Uuid,
    community_id: Option<Uuid>,
    name: Option<String>,
    topic: Option<String>,
    kind: String,
    position: i32,
}

impl From<ChannelRow> for ChannelDto {
    fn from(r: ChannelRow) -> Self {
        Self {
            id: r.id,
            community_id: r.community_id,
            name: r.name.unwrap_or_else(|| String::from("channel")),
            topic: r.topic,
            kind: r.kind,
            position: r.position,
        }
    }
}

pub async fn list_channels(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(community_id): Path<Uuid>,
) -> Result<Json<Vec<ChannelDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    evaluate_community_permissions(pool, community_id, auth.user_id).await?;

    let rows: Vec<ChannelRow> = sqlx::query_as(
        r#"
        SELECT id, community_id, name, topic, kind, position
        FROM channels
        WHERE community_id = $1
        ORDER BY position ASC, created_at ASC
        "#,
    )
    .bind(community_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

pub async fn create_channel(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(community_id): Path<Uuid>,
    Json(payload): Json<CreateChannelRequest>,
) -> Result<(StatusCode, Json<ChannelDto>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    require_community_permission(
        pool,
        community_id,
        auth.user_id,
        Permissions::MANAGE_CHANNELS,
    )
    .await?;

    let kind =
        validate_channel_kind(&payload.kind).map_err(|e| AppError::Validation(e.to_string()))?;
    let name = validate_channel_name(&payload.name, &kind)
        .map_err(|e| AppError::Validation(e.to_string()))?;
    let topic = payload
        .topic
        .map(|t| t.trim().chars().take(256).collect::<String>())
        .filter(|t| !t.is_empty());

    let next_pos: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM channels WHERE community_id = $1",
    )
    .bind(community_id)
    .fetch_one(pool)
    .await?;

    let channel_id = new_id();
    let row: ChannelRow = sqlx::query_as(
        r#"
        INSERT INTO channels (id, community_id, name, topic, kind, position)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, community_id, name, topic, kind, position
        "#,
    )
    .bind(channel_id)
    .bind(community_id)
    .bind(&name)
    .bind(&topic)
    .bind(&kind)
    .bind(next_pos)
    .fetch_one(pool)
    .await?;

    record_audit_log(
        pool,
        Some(community_id),
        auth.user_id,
        "channel.create",
        Some(channel_id),
        None,
    )
    .await;

    Ok((StatusCode::CREATED, Json(row.into())))
}

pub async fn update_channel(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(channel_id): Path<Uuid>,
    Json(payload): Json<UpdateChannelRequest>,
) -> Result<Json<ChannelDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let (community_id, _) =
        require_channel_permission(pool, channel_id, auth.user_id, Permissions::MANAGE_CHANNELS)
            .await?;

    let kind: String = sqlx::query_scalar("SELECT kind FROM channels WHERE id = $1")
        .bind(channel_id)
        .fetch_one(pool)
        .await?;

    let name = match payload.name {
        Some(raw) => Some(
            validate_channel_name(&raw, &kind).map_err(|e| AppError::Validation(e.to_string()))?,
        ),
        None => None,
    };

    let has_topic = payload.topic.is_some();
    let topic = payload
        .topic
        .map(|t| t.trim().chars().take(256).collect::<String>())
        .filter(|t| !t.is_empty());

    let row: ChannelRow = sqlx::query_as(
        r#"
        UPDATE channels
        SET
            name = COALESCE($2, name),
            topic = CASE WHEN $3 THEN $4 ELSE topic END,
            position = COALESCE($5, position)
        WHERE id = $1
        RETURNING id, community_id, name, topic, kind, position
        "#,
    )
    .bind(channel_id)
    .bind(name)
    .bind(has_topic)
    .bind(topic)
    .bind(payload.position)
    .fetch_one(pool)
    .await?;

    record_audit_log(
        pool,
        Some(community_id),
        auth.user_id,
        "channel.update",
        Some(channel_id),
        None,
    )
    .await;

    Ok(Json(row.into()))
}

pub async fn delete_channel(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(channel_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let (community_id, _) =
        require_channel_permission(pool, channel_id, auth.user_id, Permissions::MANAGE_CHANNELS)
            .await?;

    sqlx::query("DELETE FROM channels WHERE id = $1")
        .bind(channel_id)
        .execute(pool)
        .await?;

    record_audit_log(
        pool,
        Some(community_id),
        auth.user_id,
        "channel.delete",
        Some(channel_id),
        None,
    )
    .await;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn upsert_overwrite(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(channel_id): Path<Uuid>,
    Json(payload): Json<ChannelOverwriteRequest>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let (community_id, perms) =
        evaluate_channel_permissions(pool, channel_id, auth.user_id).await?;
    if !perms.contains(Permissions::MANAGE_ROLES) && !perms.contains(Permissions::MANAGE_CHANNELS) {
        return Err(AppError::Forbidden(String::from(
            "MANAGE_ROLES or MANAGE_CHANNELS permission is required.",
        )));
    }

    if payload.target_type != "role" && payload.target_type != "member" {
        return Err(AppError::Validation(String::from(
            "target_type must be 'role' or 'member'.",
        )));
    }

    let allow = Permissions::from_bits(payload.allow_mask).to_i64_bits();
    let deny = Permissions::from_bits(payload.deny_mask).to_i64_bits();

    sqlx::query(
        r#"
        INSERT INTO channel_permission_overwrites (channel_id, target_type, target_id, allow_mask, deny_mask)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (channel_id, target_type, target_id)
        DO UPDATE SET allow_mask = EXCLUDED.allow_mask, deny_mask = EXCLUDED.deny_mask
        "#,
    )
    .bind(channel_id)
    .bind(&payload.target_type)
    .bind(payload.target_id)
    .bind(allow)
    .bind(deny)
    .execute(pool)
    .await?;

    record_audit_log(
        pool,
        Some(community_id),
        auth.user_id,
        "channel.overwrite.upsert",
        Some(channel_id),
        None,
    )
    .await;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_my_channel_permissions(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(channel_id): Path<Uuid>,
) -> Result<Json<ChannelPermissionsResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let (_, perms) = evaluate_channel_permissions(pool, channel_id, auth.user_id).await?;
    Ok(Json(ChannelPermissionsResponse {
        channel_id,
        permissions: perms.bits(),
    }))
}
