use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::AppError;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Copy)]
pub struct Argon2Settings {
    pub memory_kib: u32,
    pub time_cost: u32,
    pub parallelism: u32,
}

impl Argon2Settings {
    #[must_use]
    pub fn fast_for_tests() -> Self {
        Self {
            memory_kib: 4096,
            time_cost: 1,
            parallelism: 1,
        }
    }
}

pub async fn hash_password(password: String, settings: Argon2Settings) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || {
        let params = Params::new(
            settings.memory_kib,
            settings.time_cost,
            settings.parallelism,
            None,
        )
        .map_err(|e| AppError::Internal(format!("invalid argon2 params: {e}")))?;

        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let salt = SaltString::generate(&mut OsRng);
        argon2
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| AppError::Internal(format!("password hashing failed: {e}")))
    })
    .await
    .map_err(|e| AppError::Internal(format!("argon2 task panicked: {e}")))?
}

pub async fn verify_password(password: String, stored_hash: String) -> Result<bool, AppError> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&stored_hash)
            .map_err(|e| AppError::Internal(format!("invalid stored password hash: {e}")))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(|e| AppError::Internal(format!("argon2 verify task panicked: {e}")))?
}

#[must_use]
pub fn generate_6_digit_code() -> String {
    let mut bytes = [0u8; 4];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let val = u32::from_be_bytes(bytes) % 1_000_000;
    format!("{val:06}")
}

pub fn compute_code_hmac(
    pepper: &str,
    challenge_id: Uuid,
    code: &str,
) -> Result<Vec<u8>, AppError> {
    let mut mac = HmacSha256::new_from_slice(pepper.as_bytes())
        .map_err(|e| AppError::Internal(format!("hmac init failed: {e}")))?;
    mac.update(challenge_id.as_bytes());
    mac.update(b":");
    mac.update(code.as_bytes());
    Ok(mac.finalize().into_bytes().to_vec())
}

#[must_use]
pub fn verify_code_hmac(pepper: &str, challenge_id: Uuid, code: &str, expected: &[u8]) -> bool {
    let Ok(actual) = compute_code_hmac(pepper, challenge_id, code) else {
        return false;
    };
    actual.len() == expected.len() && bool::from(actual.ct_eq(expected))
}

#[must_use]
pub fn generate_refresh_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

#[must_use]
pub fn hash_refresh_token(token: &str) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hasher.finalize().to_vec()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct JwtHeader {
    alg: String,
    typ: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccessClaims {
    pub sub: Uuid,
    pub sid: Uuid,
    pub iss: String,
    pub iat: i64,
    pub exp: i64,
    pub adm: bool,
}

#[derive(Clone)]
pub struct JwtSigner {
    signing_key: SigningKey,
    verifying_key: VerifyingKey,
    issuer: String,
    ttl_secs: u64,
}

impl std::fmt::Debug for JwtSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JwtSigner")
            .field("issuer", &self.issuer)
            .field("ttl_secs", &self.ttl_secs)
            .field("signing_key", &"[REDACTED]")
            .finish()
    }
}

impl JwtSigner {
    #[must_use]
    pub fn new(seed: &[u8; 32], issuer: impl Into<String>, ttl_secs: u64) -> Self {
        let signing_key = SigningKey::from_bytes(seed);
        let verifying_key = signing_key.verifying_key();
        Self {
            signing_key,
            verifying_key,
            issuer: issuer.into(),
            ttl_secs,
        }
    }

    pub fn sign(
        &self,
        user_id: Uuid,
        session_id: Uuid,
        is_admin: bool,
    ) -> Result<String, AppError> {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let ttl = i64::try_from(self.ttl_secs).unwrap_or(900);
        let claims = AccessClaims {
            sub: user_id,
            sid: session_id,
            iss: self.issuer.clone(),
            iat: now,
            exp: now + ttl,
            adm: is_admin,
        };

        let header = JwtHeader {
            alg: String::from("EdDSA"),
            typ: String::from("JWT"),
        };
        let header_json = serde_json::to_vec(&header)
            .map_err(|e| AppError::Internal(format!("jwt header encode failed: {e}")))?;
        let claims_json = serde_json::to_vec(&claims)
            .map_err(|e| AppError::Internal(format!("jwt claims encode failed: {e}")))?;

        let signing_input = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header_json),
            URL_SAFE_NO_PAD.encode(claims_json)
        );
        let sig = self.signing_key.sign(signing_input.as_bytes());
        Ok(format!(
            "{signing_input}.{}",
            URL_SAFE_NO_PAD.encode(sig.to_bytes())
        ))
    }

    pub fn verify(&self, token: &str) -> Result<AccessClaims, AppError> {
        let mut parts = token.split('.');
        let (Some(header_b64), Some(claims_b64), Some(sig_b64), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(AppError::Unauthorized(String::from(
                "Malformed access token.",
            )));
        };

        let header_bytes = URL_SAFE_NO_PAD
            .decode(header_b64)
            .map_err(|_| AppError::Unauthorized(String::from("Invalid token header.")))?;
        let header: JwtHeader = serde_json::from_slice(&header_bytes)
            .map_err(|_| AppError::Unauthorized(String::from("Invalid token header JSON.")))?;
        if header.alg != "EdDSA" || header.typ != "JWT" {
            return Err(AppError::Unauthorized(String::from(
                "Unsupported token algorithm.",
            )));
        }

        let sig_bytes = URL_SAFE_NO_PAD.decode(sig_b64).map_err(|_| {
            AppError::Unauthorized(String::from("Invalid token signature encoding."))
        })?;
        let sig_arr: [u8; 64] = sig_bytes
            .try_into()
            .map_err(|_| AppError::Unauthorized(String::from("Invalid token signature length.")))?;
        let sig = Signature::from_bytes(&sig_arr);

        let signing_input = format!("{header_b64}.{claims_b64}");
        self.verifying_key
            .verify(signing_input.as_bytes(), &sig)
            .map_err(|_| AppError::Unauthorized(String::from("Invalid access token signature.")))?;

        let claims_bytes = URL_SAFE_NO_PAD
            .decode(claims_b64)
            .map_err(|_| AppError::Unauthorized(String::from("Invalid token claims encoding.")))?;
        let claims: AccessClaims = serde_json::from_slice(&claims_bytes)
            .map_err(|_| AppError::Unauthorized(String::from("Invalid token claims JSON.")))?;

        let now = OffsetDateTime::now_utc().unix_timestamp();
        if claims.exp <= now || claims.iss != self.issuer {
            return Err(AppError::Unauthorized(String::from(
                "Access token expired or invalid issuer.",
            )));
        }

        Ok(claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_protocol::new_id;

    #[test]
    fn jwt_sign_verify_and_rejects_tampering() {
        let signer = JwtSigner::new(&[42u8; 32], "vox-test", 900);
        let uid = new_id();
        let sid = new_id();
        let token = signer.sign(uid, sid, false).expect("sign should succeed");

        let claims = signer.verify(&token).expect("verify should succeed");
        assert_eq!(claims.sub, uid);
        assert_eq!(claims.sid, sid);
        assert!(!claims.adm);

        let mut tampered = token.clone();
        tampered.push('x');
        assert!(signer.verify(&tampered).is_err());

        let expired_signer = JwtSigner::new(&[42u8; 32], "vox-test", 0);
        let expired = expired_signer.sign(uid, sid, false).expect("sign");
        assert!(expired_signer.verify(&expired).is_err());
    }

    #[test]
    fn hmac_verification_is_constant_time_and_rejects_wrong_code() {
        let cid = new_id();
        let mac = compute_code_hmac("pepper", cid, "042918").expect("hmac");
        assert!(verify_code_hmac("pepper", cid, "042918", &mac));
        assert!(!verify_code_hmac("pepper", cid, "042919", &mac));
        assert!(!verify_code_hmac("other-pepper", cid, "042918", &mac));
    }
}
