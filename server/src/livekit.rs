use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{config::LiveKitConfig, error::AppError};

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Serialize, Deserialize)]
struct LiveKitJwtHeader {
    alg: String,
    typ: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LiveKitVideoGrant {
    pub room_join: bool,
    pub room: String,
    pub can_publish: bool,
    pub can_subscribe: bool,
    pub can_publish_data: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_publish_sources: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LiveKitClaims {
    pub iss: String,
    pub sub: String,
    pub name: String,
    pub nbf: i64,
    pub exp: i64,
    pub video: LiveKitVideoGrant,
}

pub fn mint_room_token(
    cfg: &LiveKitConfig,
    user_id: Uuid,
    display_name: &str,
    room_name: &str,
    can_publish: bool,
    can_subscribe: bool,
) -> Result<(String, String), AppError> {
    mint_room_token_with_sources(
        cfg,
        user_id,
        display_name,
        room_name,
        can_publish,
        can_publish,
        can_publish,
        can_subscribe,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn mint_room_token_with_sources(
    cfg: &LiveKitConfig,
    user_id: Uuid,
    display_name: &str,
    room_name: &str,
    can_publish_audio: bool,
    can_publish_video: bool,
    can_share_screen: bool,
    can_subscribe: bool,
) -> Result<(String, String), AppError> {
    let url = cfg
        .url
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .ok_or_else(|| {
            AppError::ServiceUnavailable(String::from("LiveKit SFU URL is not configured."))
        })?;
    let api_key = cfg
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .ok_or_else(|| {
            AppError::ServiceUnavailable(String::from("LiveKit API key is not configured."))
        })?;
    let api_secret = cfg
        .api_secret
        .as_ref()
        .map(|s| s.expose().trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::ServiceUnavailable(String::from("LiveKit API secret is not configured."))
        })?;

    let now = OffsetDateTime::now_utc().unix_timestamp();
    let exp = now + i64::try_from(cfg.token_ttl_secs).unwrap_or(3600);

    let mut sources = Vec::new();
    if can_publish_audio {
        sources.push(String::from("microphone"));
    }
    if can_publish_video {
        sources.push(String::from("camera"));
    }
    if can_share_screen {
        sources.push(String::from("screen_share"));
        sources.push(String::from("screen_share_audio"));
    }
    let can_publish = !sources.is_empty();

    let header = LiveKitJwtHeader {
        alg: String::from("HS256"),
        typ: String::from("JWT"),
    };
    let claims = LiveKitClaims {
        iss: api_key.to_string(),
        sub: user_id.to_string(),
        name: display_name.to_string(),
        nbf: now - 5,
        exp,
        video: LiveKitVideoGrant {
            room_join: true,
            room: room_name.to_string(),
            can_publish,
            can_subscribe,
            can_publish_data: true,
            can_publish_sources: Some(sources),
        },
    };

    let header_b64 = URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&header)
            .map_err(|e| AppError::Internal(format!("JWT header error: {e}")))?,
    );
    let claims_b64 = URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&claims)
            .map_err(|e| AppError::Internal(format!("JWT claims error: {e}")))?,
    );
    let signing_input = format!("{header_b64}.{claims_b64}");

    let mut mac = HmacSha256::new_from_slice(api_secret.as_bytes())
        .map_err(|_| AppError::Internal(String::from("Invalid LiveKit HMAC secret")))?;
    mac.update(signing_input.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());

    Ok((url.to_string(), format!("{signing_input}.{sig_b64}")))
}

#[cfg(test)]
mod tests {
    use vox_protocol::Redacted;

    use super::*;

    #[test]
    fn mints_valid_hs256_livekit_room_jwt() {
        let cfg = LiveKitConfig {
            url: Some(String::from("ws://127.0.0.1:7880")),
            api_key: Some(String::from("devkey")),
            api_secret: Some(Redacted::new(String::from("secret_1234567890_secret"))),
            token_ttl_secs: 3600,
        };
        let uid = Uuid::now_v7();
        let (url, token) =
            mint_room_token(&cfg, uid, "Alice", "voice_room_1", true, true).expect("mint");
        assert_eq!(url, "ws://127.0.0.1:7880");

        let parts: Vec<&str> = token.split('.').collect();
        assert_eq!(parts.len(), 3);

        let signing_input = format!("{}.{}", parts[0], parts[1]);
        let mut mac = HmacSha256::new_from_slice(b"secret_1234567890_secret").expect("hmac");
        mac.update(signing_input.as_bytes());
        let sig_bytes = URL_SAFE_NO_PAD.decode(parts[2]).expect("sig b64");
        assert!(mac.verify_slice(&sig_bytes).is_ok());

        let claims_bytes = URL_SAFE_NO_PAD.decode(parts[1]).expect("claims b64");
        let claims: LiveKitClaims = serde_json::from_slice(&claims_bytes).expect("claims json");
        assert_eq!(claims.iss, "devkey");
        assert_eq!(claims.sub, uid.to_string());
        assert_eq!(claims.video.room, "voice_room_1");
        assert!(claims.video.room_join);
        assert!(claims.video.can_publish);
        assert_eq!(
            claims.video.can_publish_sources.as_deref(),
            Some(
                [
                    String::from("microphone"),
                    String::from("camera"),
                    String::from("screen_share"),
                    String::from("screen_share_audio"),
                ]
                .as_slice()
            )
        );
    }
}
