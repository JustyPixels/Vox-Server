use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;
use vox_protocol::{
    ChannelDto, CommunityDetails, CommunitySummary, CreateCommunityRequest, GenericMessageResponse,
    MemberDto, Permissions, RoleDto, UpdateCommunityRequest, new_id,
    validation::validate_community_name,
};

use crate::{
    auth::extractor::AuthenticatedUser,
    error::AppError,
    rbac::{evaluate_community_permissions, record_audit_log, require_community_permission},
    state::ServerState,
};

#[derive(sqlx::FromRow)]
struct CommunityRow {
    id: Uuid,
    name: String,
    description: Option<String>,
    icon_key: Option<String>,
    owner_id: Uuid,
    member_count: i64,
}

#[derive(sqlx::FromRow)]
struct ChannelRow {
    id: Uuid,
    community_id: Option<Uuid>,
    name: Option<String>,
    topic: Option<String>,
    kind: String,
    position: i32,
}

#[derive(sqlx::FromRow)]
struct RoleRow {
    id: Uuid,
    community_id: Uuid,
    name: String,
    color: Option<String>,
    position: i32,
    permissions: i64,
    is_default: bool,
}

#[derive(sqlx::FromRow)]
struct MemberRow {
    user_id: Uuid,
    username: String,
    tag: String,
    display_name: String,
    avatar_key: Option<String>,
    banner_key: Option<String>,
    bio: Option<String>,
    nickname: Option<String>,
    status: String,
    custom_status: Option<String>,
}

pub async fn load_community_details(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Uuid,
) -> Result<CommunityDetails, AppError> {
    let my_perms = evaluate_community_permissions(pool, community_id, user_id).await?;

    let row: CommunityRow = sqlx::query_as(
        r#"
        SELECT
            c.id,
            c.name,
            c.description,
            c.icon_key,
            c.owner_id,
            (SELECT COUNT(*) FROM community_members cm WHERE cm.community_id = c.id) AS member_count
        FROM communities c
        WHERE c.id = $1
        "#,
    )
    .bind(community_id)
    .fetch_one(pool)
    .await?;

    let channel_rows: Vec<ChannelRow> = sqlx::query_as(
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

    let role_rows: Vec<RoleRow> = sqlx::query_as(
        r#"
        SELECT id, community_id, name, color, position, permissions, is_default
        FROM roles
        WHERE community_id = $1
        ORDER BY position DESC, created_at ASC
        "#,
    )
    .bind(community_id)
    .fetch_all(pool)
    .await?;

    let member_rows: Vec<MemberRow> = sqlx::query_as(
        r#"
        SELECT u.id AS user_id, u.username, u.tag, u.display_name, u.avatar_key, u.banner_key, u.bio, cm.nickname, u.status, u.custom_status
        FROM community_members cm
        JOIN users u ON u.id = cm.user_id
        WHERE cm.community_id = $1
        ORDER BY cm.joined_at ASC
        "#,
    )
    .bind(community_id)
    .fetch_all(pool)
    .await?;

    let member_role_pairs: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT user_id, role_id FROM member_roles WHERE community_id = $1")
            .bind(community_id)
            .fetch_all(pool)
            .await?;

    let channels = channel_rows
        .into_iter()
        .map(|c| ChannelDto {
            id: c.id,
            community_id: c.community_id,
            name: c.name.unwrap_or_else(|| String::from("channel")),
            topic: c.topic,
            kind: c.kind,
            position: c.position,
        })
        .collect();

    let roles = role_rows
        .into_iter()
        .map(|r| RoleDto {
            id: r.id,
            community_id: r.community_id,
            name: r.name,
            color: r.color,
            position: r.position,
            permissions: Permissions::from_i64_bits(r.permissions).bits(),
            is_default: r.is_default,
        })
        .collect();

    let owner_id = row.owner_id;
    let members = member_rows
        .into_iter()
        .map(|m| {
            let role_ids = member_role_pairs
                .iter()
                .filter(|(uid, _)| *uid == m.user_id)
                .map(|(_, rid)| *rid)
                .collect();
            MemberDto {
                user_id: m.user_id,
                username: m.username,
                tag: m.tag,
                display_name: m.display_name,
                avatar_key: m.avatar_key,
                banner_key: m.banner_key,
                bio: m.bio,
                nickname: m.nickname,
                status: m.status,
                custom_status: m.custom_status,
                role_ids,
                is_owner: m.user_id == owner_id,
            }
        })
        .collect();

    Ok(CommunityDetails {
        community: CommunitySummary {
            id: row.id,
            name: row.name,
            description: row.description,
            icon_key: row.icon_key,
            owner_id: row.owner_id,
            my_permissions: my_perms.bits(),
            member_count: row.member_count,
        },
        channels,
        roles,
        members,
    })
}

pub async fn list_communities(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
) -> Result<Json<Vec<CommunitySummary>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let rows: Vec<CommunityRow> = sqlx::query_as(
        r#"
        SELECT
            c.id,
            c.name,
            c.description,
            c.icon_key,
            c.owner_id,
            (SELECT COUNT(*) FROM community_members cm2 WHERE cm2.community_id = c.id) AS member_count
        FROM communities c
        JOIN community_members cm ON cm.community_id = c.id
        WHERE cm.user_id = $1
        ORDER BY c.created_at ASC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(pool)
    .await?;

    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        let perms = evaluate_community_permissions(pool, row.id, auth.user_id).await?;
        result.push(CommunitySummary {
            id: row.id,
            name: row.name,
            description: row.description,
            icon_key: row.icon_key,
            owner_id: row.owner_id,
            my_permissions: perms.bits(),
            member_count: row.member_count,
        });
    }

    Ok(Json(result))
}

pub async fn create_community(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateCommunityRequest>,
) -> Result<(StatusCode, Json<CommunityDetails>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let name =
        validate_community_name(&payload.name).map_err(|e| AppError::Validation(e.to_string()))?;
    let description = payload
        .description
        .map(|d| d.trim().chars().take(500).collect::<String>())
        .filter(|d| !d.is_empty());

    let community_id = new_id();
    let default_role_id = new_id();
    let general_channel_id = new_id();
    let lounge_channel_id = new_id();

    let mut tx = pool.begin().await?;

    sqlx::query(
        r#"
        INSERT INTO communities (id, name, description, owner_id)
        VALUES ($1, $2, $3, $4)
        "#,
    )
    .bind(community_id)
    .bind(&name)
    .bind(&description)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO community_members (community_id, user_id) VALUES ($1, $2)")
        .bind(community_id)
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        r#"
        INSERT INTO roles (id, community_id, name, position, permissions, is_default)
        VALUES ($1, $2, '@everyone', 0, $3, TRUE)
        "#,
    )
    .bind(default_role_id)
    .bind(community_id)
    .bind(Permissions::DEFAULT_MEMBER.to_i64_bits())
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO channels (id, community_id, name, topic, kind, position)
        VALUES ($1, $2, 'general', 'General community discussion', 'text', 0)
        "#,
    )
    .bind(general_channel_id)
    .bind(community_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO channels (id, community_id, name, kind, position)
        VALUES ($1, $2, 'Lounge', 'voice', 1)
        "#,
    )
    .bind(lounge_channel_id)
    .bind(community_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    record_audit_log(
        pool,
        Some(community_id),
        auth.user_id,
        "community.create",
        Some(community_id),
        Some(json!({ "name": name })),
    )
    .await;

    let details = load_community_details(pool, community_id, auth.user_id).await?;
    Ok((StatusCode::CREATED, Json(details)))
}

pub async fn get_community(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(community_id): Path<Uuid>,
) -> Result<Json<CommunityDetails>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let mut details = load_community_details(pool, community_id, auth.user_id).await?;
    let member_ids: Vec<Uuid> = details.members.iter().map(|m| m.user_id).collect();
    let live_statuses = state.gateway.effective_statuses(&member_ids).await;
    for member in &mut details.members {
        if let Some(status) = live_statuses.get(&member.user_id) {
            member.status = status.clone();
        }
    }
    Ok(Json(details))
}

pub async fn update_community(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(community_id): Path<Uuid>,
    Json(payload): Json<UpdateCommunityRequest>,
) -> Result<Json<CommunityDetails>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    require_community_permission(pool, community_id, auth.user_id, Permissions::MANAGE_SERVER)
        .await?;

    let name = match payload.name {
        Some(raw) => {
            Some(validate_community_name(&raw).map_err(|e| AppError::Validation(e.to_string()))?)
        }
        None => None,
    };

    let has_desc = payload.description.is_some();
    let desc = payload
        .description
        .map(|d| d.trim().chars().take(500).collect::<String>())
        .filter(|d| !d.is_empty());

    sqlx::query(
        r#"
        UPDATE communities
        SET
            name = COALESCE($2, name),
            description = CASE WHEN $3 THEN $4 ELSE description END,
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(community_id)
    .bind(name)
    .bind(has_desc)
    .bind(desc)
    .execute(pool)
    .await?;

    record_audit_log(
        pool,
        Some(community_id),
        auth.user_id,
        "community.update",
        Some(community_id),
        None,
    )
    .await;

    let mut details = load_community_details(pool, community_id, auth.user_id).await?;
    let member_ids: Vec<Uuid> = details.members.iter().map(|m| m.user_id).collect();
    let live_statuses = state.gateway.effective_statuses(&member_ids).await;
    for member in &mut details.members {
        if let Some(status) = live_statuses.get(&member.user_id) {
            member.status = status.clone();
        }
    }
    Ok(Json(details))
}

pub async fn delete_community(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(community_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let owner_id: Option<Uuid> =
        sqlx::query_scalar("SELECT owner_id FROM communities WHERE id = $1")
            .bind(community_id)
            .fetch_optional(pool)
            .await?;

    let Some(owner_id) = owner_id else {
        return Err(AppError::NotFound);
    };

    if owner_id != auth.user_id {
        return Err(AppError::Forbidden(String::from(
            "Only the community owner can delete a community.",
        )));
    }

    sqlx::query("DELETE FROM communities WHERE id = $1")
        .bind(community_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn leave_community(
    State(state): State<Arc<ServerState>>,
    auth: AuthenticatedUser,
    Path(community_id): Path<Uuid>,
) -> Result<Json<GenericMessageResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database unavailable.")))?;

    let owner_id: Option<Uuid> =
        sqlx::query_scalar("SELECT owner_id FROM communities WHERE id = $1")
            .bind(community_id)
            .fetch_optional(pool)
            .await?;

    let Some(owner_id) = owner_id else {
        return Err(AppError::NotFound);
    };

    if owner_id == auth.user_id {
        return Err(AppError::BadRequest(String::from(
            "Community owners cannot leave; delete the community instead.",
        )));
    }

    let res = sqlx::query("DELETE FROM community_members WHERE community_id = $1 AND user_id = $2")
        .bind(community_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::Forbidden(String::from(
            "You are not a member of this community.",
        )));
    }

    Ok(Json(GenericMessageResponse {
        message: String::from("Left community."),
    }))
}
