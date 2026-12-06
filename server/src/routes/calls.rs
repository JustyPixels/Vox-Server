use std::sync::Arc;

use axum::{Json, extract::State};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use time::OffsetDateTime;
use uuid::Uuid;
use vox_protocol::{IceServerDto, IceServersResponse};

use crate::{auth::extractor::AuthenticatedUser, error::AppError, state::ServerState};

type HmacSha1 = Hmac<Sha1>;

pub fn build_coturn_credentials(
    user_id: Uuid,
    secret: &str,
    ttl_secs: u64,
    now_unix: i64,
) -> Result<(String, String), AppError> {
    let expiry = now_unix + i64::try_from(ttl_secs).unwrap_or(3600);
    let username = format!("{expiry}:{user_id}");
    let mut mac = HmacSha1::new_from_slice(secret.as_bytes())
        .map_err(|_| AppError::Internal(String::from("Invalid TURN HMAC secret")))?;
    mac.update(username.as_bytes());
    let credential = BASE64_STANDARD.encode(mac.finalize().into_bytes());
    Ok((username, credential))
}

pub async fn mint_ice_servers(
    State(state): State<Arc<ServerState>>,
    user: AuthenticatedUser,
) -> Result<Json<IceServersResponse>, AppError> {
    let turn_cfg = &state.config.turn;
    let mut ice_servers = Vec::new();

    if !turn_cfg.stun_urls.is_empty() {
        ice_servers.push(IceServerDto {
            urls: turn_cfg.stun_urls.clone(),
            username: None,
            credential: None,
        });
    }

    let mut turn_configured = false;
    if !turn_cfg.turn_urls.is_empty()
        && let Some(secret) = turn_cfg.turn_static_secret.as_ref()
    {
        let now_unix = OffsetDateTime::now_utc().unix_timestamp();
        let (username, credential) = build_coturn_credentials(
            user.user_id,
            secret.expose(),
            turn_cfg.turn_ttl_secs,
            now_unix,
        )?;
        ice_servers.push(IceServerDto {
            urls: turn_cfg.turn_urls.clone(),
            username: Some(username),
            credential: Some(credential),
        });
        turn_configured = true;
    }

    Ok(Json(IceServersResponse {
        ice_servers,
        ttl_seconds: turn_cfg.turn_ttl_secs,
        turn_configured,
        p2p_allowed: turn_cfg.p2p_allowed,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mints_deterministic_coturn_hmac_sha1_credentials() {
        let user_id = Uuid::parse_str("0193a2f1-0000-7000-8000-000000000001").expect("uuid");
        let (username, cred1) =
            build_coturn_credentials(user_id, "super-secret-coturn-key", 3600, 1_700_000_000)
                .expect("mint");
        let (username2, cred2) =
            build_coturn_credentials(user_id, "super-secret-coturn-key", 3600, 1_700_000_000)
                .expect("mint");
        assert_eq!(username, "1700003600:0193a2f1-0000-7000-8000-000000000001");
        assert_eq!(username, username2);
        assert_eq!(cred1, cred2);
        assert!(!cred1.is_empty());
    }
}
