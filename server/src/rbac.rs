use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;
use vox_protocol::{Permissions, new_id};

use crate::error::AppError;

#[derive(sqlx::FromRow)]
struct OverwriteRow {
    target_type: String,
    target_id: Uuid,
    allow_mask: i64,
    deny_mask: i64,
}

pub async fn evaluate_community_permissions(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Uuid,
) -> Result<Permissions, AppError> {
    let owner_id: Option<Uuid> =
        sqlx::query_scalar("SELECT owner_id FROM communities WHERE id = $1")
            .bind(community_id)
            .fetch_optional(pool)
            .await?;

    let Some(owner_id) = owner_id else {
        return Err(AppError::NotFound);
    };

    let is_member: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM community_members WHERE community_id = $1 AND user_id = $2)",
    )
    .bind(community_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    if !is_member {
        return Err(AppError::Forbidden(String::from(
            "You are not a member of this community.",
        )));
    }

    if owner_id == user_id {
        return Ok(Permissions::ADMINISTRATOR);
    }

    let role_masks: Vec<i64> = sqlx::query_scalar(
        r#"
        SELECT r.permissions
        FROM roles r
        WHERE r.community_id = $1
          AND (
            r.is_default = TRUE
            OR EXISTS (
                SELECT 1 FROM member_roles mr
                WHERE mr.community_id = $1 AND mr.user_id = $2 AND mr.role_id = r.id
            )
          )
        "#,
    )
    .bind(community_id)
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut combined = Permissions::NONE;
    for raw in role_masks {
        combined = combined.union(Permissions::from_i64_bits(raw));
    }
    Ok(combined)
}

pub async fn evaluate_channel_permissions(
    pool: &PgPool,
    channel_id: Uuid,
    user_id: Uuid,
) -> Result<(Uuid, Permissions), AppError> {
    let community_id: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT community_id FROM channels WHERE id = $1")
            .bind(channel_id)
            .fetch_optional(pool)
            .await?;

    let Some(Some(community_id)) = community_id else {
        return Err(AppError::NotFound);
    };

    let base = evaluate_community_permissions(pool, community_id, user_id).await?;
    if base.contains(Permissions::ADMINISTRATOR) {
        return Ok((community_id, Permissions::ADMINISTRATOR));
    }

    let default_role_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM roles WHERE community_id = $1 AND is_default = TRUE LIMIT 1",
    )
    .bind(community_id)
    .fetch_optional(pool)
    .await?;

    let assigned_role_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT role_id FROM member_roles WHERE community_id = $1 AND user_id = $2",
    )
    .bind(community_id)
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let overwrites: Vec<OverwriteRow> = sqlx::query_as(
        "SELECT target_type, target_id, allow_mask, deny_mask FROM channel_permission_overwrites WHERE channel_id = $1",
    )
    .bind(channel_id)
    .fetch_all(pool)
    .await?;

    let mut effective = base;

    // 1. Apply @everyone role overwrite
    if let Some(def_id) = default_role_id
        && let Some(ow) = overwrites
            .iter()
            .find(|o| o.target_type == "role" && o.target_id == def_id)
    {
        effective = effective.apply_overwrite(
            Permissions::from_i64_bits(ow.allow_mask),
            Permissions::from_i64_bits(ow.deny_mask),
        );
    }

    // 2. Apply combined assigned role overwrites (deny then allow)
    let mut role_allow = Permissions::NONE;
    let mut role_deny = Permissions::NONE;
    for ow in overwrites
        .iter()
        .filter(|o| o.target_type == "role" && assigned_role_ids.contains(&o.target_id))
    {
        role_allow = role_allow.union(Permissions::from_i64_bits(ow.allow_mask));
        role_deny = role_deny.union(Permissions::from_i64_bits(ow.deny_mask));
    }
    effective = effective.apply_overwrite(role_allow, role_deny);

    // 3. Apply member-specific overwrite
    if let Some(ow) = overwrites
        .iter()
        .find(|o| o.target_type == "member" && o.target_id == user_id)
    {
        effective = effective.apply_overwrite(
            Permissions::from_i64_bits(ow.allow_mask),
            Permissions::from_i64_bits(ow.deny_mask),
        );
    }

    Ok((community_id, effective))
}

pub async fn require_community_permission(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Uuid,
    required: Permissions,
) -> Result<Permissions, AppError> {
    let perms = evaluate_community_permissions(pool, community_id, user_id).await?;
    if !perms.contains(required) {
        return Err(AppError::Forbidden(String::from(
            "You do not have permission to perform this action.",
        )));
    }
    Ok(perms)
}

pub async fn require_channel_permission(
    pool: &PgPool,
    channel_id: Uuid,
    user_id: Uuid,
    required: Permissions,
) -> Result<(Uuid, Permissions), AppError> {
    let (community_id, perms) = evaluate_channel_permissions(pool, channel_id, user_id).await?;
    if !perms.contains(required) {
        return Err(AppError::Forbidden(String::from(
            "You do not have permission to perform this action in this channel.",
        )));
    }
    Ok((community_id, perms))
}

pub async fn record_audit_log(
    pool: &PgPool,
    community_id: Option<Uuid>,
    actor_id: Uuid,
    action: &str,
    target_id: Option<Uuid>,
    metadata: Option<Value>,
) {
    let _ = sqlx::query(
        r#"
        INSERT INTO audit_logs (id, community_id, actor_id, action, target_id, metadata)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(new_id())
    .bind(community_id)
    .bind(actor_id)
    .bind(action)
    .bind(target_id)
    .bind(metadata)
    .execute(pool)
    .await;
}
