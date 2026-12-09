use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use sqlx::FromRow;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;
use vox_protocol::{
    BlockedUserDto, FriendRequestDto, FriendUserDto, FriendsOverviewResponse, GatewayServerEvent,
    SendFriendRequestPayload, SendFriendRequestResponse, new_id,
};

use crate::{
    auth::extractor::AuthenticatedUser, error::AppError, routes::users::resolve_user_id_by_handle,
    state::ServerState,
};

#[derive(Debug, FromRow)]
struct FriendRow {
    user_id: Uuid,
    username: String,
    tag: String,
    display_name: String,
    avatar_key: Option<String>,
    banner_key: Option<String>,
    bio: Option<String>,
    custom_status: Option<String>,
    since: OffsetDateTime,
}

#[derive(Debug, FromRow)]
struct RequestRow {
    id: Uuid,
    user_id: Uuid,
    username: String,
    tag: String,
    display_name: String,
    avatar_key: Option<String>,
    custom_status: Option<String>,
    created_at: OffsetDateTime,
}

#[derive(Debug, FromRow)]
struct BlockedRow {
    user_id: Uuid,
    username: String,
    tag: String,
    display_name: String,
    avatar_key: Option<String>,
    blocked_at: OffsetDateTime,
}

#[derive(Debug, FromRow)]
struct UserSummaryRow {
    username: String,
    tag: String,
    display_name: String,
    avatar_key: Option<String>,
    banner_key: Option<String>,
    bio: Option<String>,
    custom_status: Option<String>,
}

fn canonical_pair(a: Uuid, b: Uuid) -> (Uuid, Uuid) {
    if a < b { (a, b) } else { (b, a) }
}

fn format_ts(ts: OffsetDateTime) -> String {
    ts.format(&Rfc3339)
        .unwrap_or_else(|_| String::from("1970-01-01T00:00:00Z"))
}

pub async fn list_friends(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
) -> Result<Json<FriendsOverviewResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database is not configured")))?;

    let friend_rows = sqlx::query_as::<_, FriendRow>(
        "SELECT
            u.id AS user_id,
            u.username,
            u.tag,
            u.display_name,
            u.avatar_key,
            u.banner_key,
            u.bio,
            u.custom_status,
            f.created_at AS since
         FROM friendships f
         JOIN users u ON u.id = CASE WHEN f.user_a = $1 THEN f.user_b ELSE f.user_a END
         WHERE f.user_a = $1 OR f.user_b = $1
         ORDER BY u.display_name ASC",
    )
    .bind(user.user_id)
    .fetch_all(pool)
    .await?;

    let incoming_rows = sqlx::query_as::<_, RequestRow>(
        "SELECT
            fr.id,
            u.id AS user_id,
            u.username,
            u.tag,
            u.display_name,
            u.avatar_key,
            u.custom_status,
            fr.created_at
         FROM friend_requests fr
         JOIN users u ON u.id = fr.sender_id
         WHERE fr.recipient_id = $1
         ORDER BY fr.created_at DESC",
    )
    .bind(user.user_id)
    .fetch_all(pool)
    .await?;

    let outgoing_rows = sqlx::query_as::<_, RequestRow>(
        "SELECT
            fr.id,
            u.id AS user_id,
            u.username,
            u.tag,
            u.display_name,
            u.avatar_key,
            u.custom_status,
            fr.created_at
         FROM friend_requests fr
         JOIN users u ON u.id = fr.recipient_id
         WHERE fr.sender_id = $1
         ORDER BY fr.created_at DESC",
    )
    .bind(user.user_id)
    .fetch_all(pool)
    .await?;

    let blocked_rows = sqlx::query_as::<_, BlockedRow>(
        "SELECT
            u.id AS user_id,
            u.username,
            u.tag,
            u.display_name,
            u.avatar_key,
            ub.created_at AS blocked_at
         FROM user_blocks ub
         JOIN users u ON u.id = ub.blocked_id
         WHERE ub.blocker_id = $1
         ORDER BY ub.created_at DESC",
    )
    .bind(user.user_id)
    .fetch_all(pool)
    .await?;

    let all_ids: Vec<Uuid> = friend_rows
        .iter()
        .map(|r| r.user_id)
        .chain(incoming_rows.iter().map(|r| r.user_id))
        .chain(outgoing_rows.iter().map(|r| r.user_id))
        .collect();
    let statuses = state.gateway.effective_statuses(&all_ids).await;

    let friends = friend_rows
        .into_iter()
        .map(|r| FriendUserDto {
            status: statuses
                .get(&r.user_id)
                .cloned()
                .unwrap_or_else(|| String::from("offline")),
            user_id: r.user_id,
            username: r.username,
            tag: r.tag,
            display_name: r.display_name,
            avatar_key: r.avatar_key,
            banner_key: r.banner_key,
            bio: r.bio,
            custom_status: r.custom_status,
            since: format_ts(r.since),
        })
        .collect();

    let incoming_requests = incoming_rows
        .into_iter()
        .map(|r| FriendRequestDto {
            id: r.id,
            direction: String::from("incoming"),
            status: statuses
                .get(&r.user_id)
                .cloned()
                .unwrap_or_else(|| String::from("offline")),
            user_id: r.user_id,
            username: r.username,
            tag: r.tag,
            display_name: r.display_name,
            avatar_key: r.avatar_key,
            custom_status: r.custom_status,
            created_at: format_ts(r.created_at),
        })
        .collect();

    let outgoing_requests = outgoing_rows
        .into_iter()
        .map(|r| FriendRequestDto {
            id: r.id,
            direction: String::from("outgoing"),
            status: statuses
                .get(&r.user_id)
                .cloned()
                .unwrap_or_else(|| String::from("offline")),
            user_id: r.user_id,
            username: r.username,
            tag: r.tag,
            display_name: r.display_name,
            avatar_key: r.avatar_key,
            custom_status: r.custom_status,
            created_at: format_ts(r.created_at),
        })
        .collect();

    let blocked = blocked_rows
        .into_iter()
        .map(|r| BlockedUserDto {
            user_id: r.user_id,
            username: r.username,
            tag: r.tag,
            display_name: r.display_name,
            avatar_key: r.avatar_key,
            blocked_at: format_ts(r.blocked_at),
        })
        .collect();

    Ok(Json(FriendsOverviewResponse {
        friends,
        incoming_requests,
        outgoing_requests,
        blocked,
    }))
}

pub async fn send_friend_request(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
    Json(payload): Json<SendFriendRequestPayload>,
) -> Result<(StatusCode, Json<SendFriendRequestResponse>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database is not configured")))?;

    let rate_key = format!("friend_req:{}", user.user_id);
    if let Err(retry_after_secs) = state.rate_limiter.check(&rate_key, 10, 60) {
        return Err(AppError::RateLimited { retry_after_secs });
    }

    let target_id = resolve_user_id_by_handle(pool, &payload.username).await?;
    let target: UserSummaryRow = sqlx::query_as(
        "SELECT username, tag, display_name, avatar_key, banner_key, bio, custom_status FROM users WHERE id = $1",
    )
    .bind(target_id)
    .fetch_one(pool)
    .await?;
    let UserSummaryRow {
        username: target_username,
        tag: target_tag,
        display_name: target_display_name,
        avatar_key: target_avatar_key,
        banner_key: target_banner_key,
        bio: target_bio,
        custom_status: target_custom_status,
    } = target;

    if target_id == user.user_id {
        return Err(AppError::Validation(String::from(
            "You cannot send a friend request to yourself.",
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
    .bind(target_id)
    .fetch_one(pool)
    .await?;

    if is_blocked {
        return Err(AppError::Forbidden(String::from(
            "Friend requests cannot be sent between blocked users.",
        )));
    }

    let (user_a, user_b) = canonical_pair(user.user_id, target_id);
    let already_friends: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM friendships WHERE user_a = $1 AND user_b = $2)",
    )
    .bind(user_a)
    .bind(user_b)
    .fetch_one(pool)
    .await?;

    if already_friends {
        return Err(AppError::Conflict(String::from(
            "You are already friends with this user.",
        )));
    }

    let duplicate_outgoing: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM friend_requests WHERE sender_id = $1 AND recipient_id = $2
        )",
    )
    .bind(user.user_id)
    .bind(target_id)
    .fetch_one(pool)
    .await?;

    if duplicate_outgoing {
        return Err(AppError::Conflict(String::from(
            "Friend request already sent.",
        )));
    }

    // Check for reciprocal incoming request -> auto-accept!
    let reciprocal_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM friend_requests WHERE sender_id = $1 AND recipient_id = $2",
    )
    .bind(target_id)
    .bind(user.user_id)
    .fetch_optional(pool)
    .await?;

    if let Some(req_id) = reciprocal_id {
        let mut tx = pool.begin().await?;
        let since = sqlx::query_scalar::<_, OffsetDateTime>(
            "INSERT INTO friendships (user_a, user_b)
             VALUES ($1, $2)
             ON CONFLICT (user_a, user_b) DO UPDATE SET user_a = EXCLUDED.user_a
             RETURNING created_at",
        )
        .bind(user_a)
        .bind(user_b)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query("DELETE FROM friend_requests WHERE id = $1")
            .bind(req_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;

        state
            .gateway
            .publish_to_users(
                &[user.user_id, target_id],
                GatewayServerEvent::FriendUpdate {
                    kind: String::from("friend_added"),
                    user_id: target_id,
                    request_id: Some(req_id),
                },
            )
            .await;

        let target_status = state.gateway.effective_status(target_id).await;
        return Ok((
            StatusCode::OK,
            Json(SendFriendRequestResponse {
                status: String::from("accepted"),
                request: None,
                friend: Some(FriendUserDto {
                    user_id: target_id,
                    username: target_username,
                    tag: target_tag,
                    display_name: target_display_name,
                    avatar_key: target_avatar_key,
                    banner_key: target_banner_key,
                    bio: target_bio,
                    status: target_status,
                    custom_status: target_custom_status,
                    since: format_ts(since),
                }),
            }),
        ));
    }

    let request_id = new_id();
    let created_at = sqlx::query_scalar::<_, OffsetDateTime>(
        "INSERT INTO friend_requests (id, sender_id, recipient_id)
         VALUES ($1, $2, $3)
         RETURNING created_at",
    )
    .bind(request_id)
    .bind(user.user_id)
    .bind(target_id)
    .fetch_one(pool)
    .await?;

    let caller_info: (String, String, String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT username, tag, display_name, avatar_key, custom_status FROM users WHERE id = $1",
    )
    .bind(user.user_id)
    .fetch_one(pool)
    .await?;

    let caller_status = state.gateway.effective_status(user.user_id).await;
    let target_status = state.gateway.effective_status(target_id).await;

    let incoming_for_target = FriendRequestDto {
        id: request_id,
        direction: String::from("incoming"),
        user_id: user.user_id,
        username: caller_info.0,
        tag: caller_info.1,
        display_name: caller_info.2,
        avatar_key: caller_info.3,
        status: caller_status,
        custom_status: caller_info.4,
        created_at: format_ts(created_at),
    };

    state
        .gateway
        .publish_to_users(
            &[target_id],
            GatewayServerEvent::FriendRequestCreate(Box::new(incoming_for_target)),
        )
        .await;

    let outgoing_for_caller = FriendRequestDto {
        id: request_id,
        direction: String::from("outgoing"),
        user_id: target_id,
        username: target_username,
        tag: target_tag,
        display_name: target_display_name,
        avatar_key: target_avatar_key,
        status: target_status,
        custom_status: target_custom_status,
        created_at: format_ts(created_at),
    };

    Ok((
        StatusCode::CREATED,
        Json(SendFriendRequestResponse {
            status: String::from("pending"),
            request: Some(outgoing_for_caller),
            friend: None,
        }),
    ))
}

pub async fn accept_friend_request(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
    Path(request_id): Path<Uuid>,
) -> Result<Json<FriendUserDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database is not configured")))?;

    let row: (Uuid, Uuid) =
        sqlx::query_as("SELECT sender_id, recipient_id FROM friend_requests WHERE id = $1")
            .bind(request_id)
            .fetch_optional(pool)
            .await?
            .ok_or(AppError::NotFound)?;

    if row.1 != user.user_id {
        return Err(AppError::Forbidden(String::from(
            "Only the recipient can accept this friend request.",
        )));
    }

    let sender_id = row.0;
    let is_blocked: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM user_blocks
            WHERE (blocker_id = $1 AND blocked_id = $2)
               OR (blocker_id = $2 AND blocked_id = $1)
        )",
    )
    .bind(user.user_id)
    .bind(sender_id)
    .fetch_one(pool)
    .await?;

    if is_blocked {
        return Err(AppError::Forbidden(String::from(
            "Cannot accept friend request from a blocked user.",
        )));
    }

    let (user_a, user_b) = canonical_pair(user.user_id, sender_id);
    let mut tx = pool.begin().await?;
    let since = sqlx::query_scalar::<_, OffsetDateTime>(
        "INSERT INTO friendships (user_a, user_b)
         VALUES ($1, $2)
         ON CONFLICT (user_a, user_b) DO UPDATE SET user_a = EXCLUDED.user_a
         RETURNING created_at",
    )
    .bind(user_a)
    .bind(user_b)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM friend_requests WHERE id = $1")
        .bind(request_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let sender_info: UserSummaryRow = sqlx::query_as(
        "SELECT username, tag, display_name, avatar_key, banner_key, bio, custom_status FROM users WHERE id = $1",
    )
    .bind(sender_id)
    .fetch_one(pool)
    .await?;

    state
        .gateway
        .publish_to_users(
            &[user.user_id, sender_id],
            GatewayServerEvent::FriendUpdate {
                kind: String::from("friend_added"),
                user_id: sender_id,
                request_id: Some(request_id),
            },
        )
        .await;

    let sender_status = state.gateway.effective_status(sender_id).await;
    Ok(Json(FriendUserDto {
        user_id: sender_id,
        username: sender_info.username,
        tag: sender_info.tag,
        display_name: sender_info.display_name,
        avatar_key: sender_info.avatar_key,
        banner_key: sender_info.banner_key,
        bio: sender_info.bio,
        status: sender_status,
        custom_status: sender_info.custom_status,
        since: format_ts(since),
    }))
}

pub async fn delete_friend_request(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
    Path(request_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database is not configured")))?;

    let row: (Uuid, Uuid) =
        sqlx::query_as("SELECT sender_id, recipient_id FROM friend_requests WHERE id = $1")
            .bind(request_id)
            .fetch_optional(pool)
            .await?
            .ok_or(AppError::NotFound)?;

    if row.0 != user.user_id && row.1 != user.user_id {
        return Err(AppError::Forbidden(String::from(
            "You are not a party to this friend request.",
        )));
    }

    sqlx::query("DELETE FROM friend_requests WHERE id = $1")
        .bind(request_id)
        .execute(pool)
        .await?;

    state
        .gateway
        .publish_to_users(
            &[row.0, row.1],
            GatewayServerEvent::FriendUpdate {
                kind: String::from("request_removed"),
                user_id: user.user_id,
                request_id: Some(request_id),
            },
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_friend(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
    Path(target_user_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database is not configured")))?;

    let (user_a, user_b) = canonical_pair(user.user_id, target_user_id);
    let result = sqlx::query("DELETE FROM friendships WHERE user_a = $1 AND user_b = $2")
        .bind(user_a)
        .bind(user_b)
        .execute(pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }

    state
        .gateway
        .publish_to_users(
            &[user.user_id, target_user_id],
            GatewayServerEvent::FriendUpdate {
                kind: String::from("friend_removed"),
                user_id: target_user_id,
                request_id: None,
            },
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn block_user(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
    Path(target_user_id): Path<Uuid>,
) -> Result<Json<BlockedUserDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database is not configured")))?;

    if target_user_id == user.user_id {
        return Err(AppError::Validation(String::from(
            "You cannot block yourself.",
        )));
    }

    let target: (String, String, String, Option<String>) =
        sqlx::query_as("SELECT username, tag, display_name, avatar_key FROM users WHERE id = $1")
            .bind(target_user_id)
            .fetch_optional(pool)
            .await?
            .ok_or(AppError::NotFound)?;

    let (user_a, user_b) = canonical_pair(user.user_id, target_user_id);
    let mut tx = pool.begin().await?;
    let blocked_at = sqlx::query_scalar::<_, OffsetDateTime>(
        "INSERT INTO user_blocks (blocker_id, blocked_id)
         VALUES ($1, $2)
         ON CONFLICT (blocker_id, blocked_id) DO UPDATE SET blocker_id = EXCLUDED.blocker_id
         RETURNING created_at",
    )
    .bind(user.user_id)
    .bind(target_user_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM friendships WHERE user_a = $1 AND user_b = $2")
        .bind(user_a)
        .bind(user_b)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "DELETE FROM friend_requests
         WHERE (sender_id = $1 AND recipient_id = $2)
            OR (sender_id = $2 AND recipient_id = $1)",
    )
    .bind(user.user_id)
    .bind(target_user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    state
        .gateway
        .publish_to_users(
            &[user.user_id, target_user_id],
            GatewayServerEvent::FriendUpdate {
                kind: String::from("blocked"),
                user_id: target_user_id,
                request_id: None,
            },
        )
        .await;

    Ok(Json(BlockedUserDto {
        user_id: target_user_id,
        username: target.0,
        tag: target.1,
        display_name: target.2,
        avatar_key: target.3,
        blocked_at: format_ts(blocked_at),
    }))
}

pub async fn unblock_user(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
    Path(target_user_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable(String::from("Database is not configured")))?;

    sqlx::query("DELETE FROM user_blocks WHERE blocker_id = $1 AND blocked_id = $2")
        .bind(user.user_id)
        .bind(target_user_id)
        .execute(pool)
        .await?;

    state
        .gateway
        .publish_to_users(
            &[user.user_id],
            GatewayServerEvent::FriendUpdate {
                kind: String::from("unblocked"),
                user_id: target_user_id,
                request_id: None,
            },
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
