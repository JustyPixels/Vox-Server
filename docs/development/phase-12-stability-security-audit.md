# Phase 12 — Stability, Optimization & Security Audit Report

> **Date:** 2026-12-05
> **Status:** Complete

---

## 1. Performance & Bundle Optimization

### Frontend Bundle Splitting (`apps/desktop/vite.config.ts` & `src/lib/sfuClient.ts`)
- Converted `livekit-client` in `sfuClient.ts` to dynamic `await import("livekit-client")` inside `connect()` (loaded only when entering an SFU voice channel or SFU call).
- Added Rollup `manualChunks` splitting `vendor-react`, `vendor-radix`, `vendor-icons`, and `vendor-livekit`.
- **Observed Vite Production Build (`apps/desktop/dist/assets/`):**
  - `index-*.js`: `211.82 kB` (`51.93 kB` gzip)
  - `vendor-react-*.js`: `264.67 kB` (`81.25 kB` gzip)
  - `vendor-radix-*.js`: `112.70 kB` (`37.19 kB` gzip)
  - `vendor-icons-*.js`: `25.22 kB` (`5.42 kB` gzip)
  - `vendor-livekit-*.js` (lazy-loaded on demand): `615.18 kB` (`163.58 kB` gzip)
  - Initial startup JS reduced from `1,184.26 kB` (`326.94 kB` gzip) in Phase 11 to `614.41 kB` (`175.79 kB` gzip).

### Message List Virtualization (`apps/desktop/src/components/layout/MessageView.tsx`)
- Integrated `@tanstack/react-virtual` (`useVirtualizer` with `measureElement` and `overscan: 8`) for live channels with `> 40` messages, keeping DOM node count bounded regardless of channel history length.
- Added near-bottom auto-scroll when new messages arrive.

---

## 2. Reconnect, Media & Memory Resilience

### Desktop Gateway Client (`apps/desktop/src-tauri/src/gateway_client.rs`)
- **Jittered Exponential Backoff:** `compute_reconnect_backoff_ms` scales from `1s` up to `30s` base with ±25% random jitter (`500 ms`–`37,500 ms`) to prevent thundering-herd reconnects.
- **Heartbeat ACK Watchdog:** Tracks `awaiting_ack`; if a heartbeat tick fires without an inbound `HeartbeatAck` or `Dispatch` since the previous heartbeat, the client closes and reconnects rather than hanging on a half-open TCP socket.
- **Silent Token Refresh on 401:** Reads the latest `access_token` from `DesktopState::session` before each connect and automatically rotates via `KeyringSecretStore::load_refresh_token` + `/api/v1/auth/refresh` on `401 Unauthorized`.
- **Outbox Auto-Flush & State Resync (`AppShell.tsx` & `messageStore.ts`):** Reconnects and `INVALID_SESSION { resync_required: true }` automatically flush queued SQLite `message_outbox` items, refresh read states/DMs, and reload the active channel.

### Server Resource Bounds (`server/src/gateway.rs`, `server/src/auth/rate_limit.rs`)
- **Gateway Connection Cap:** Enforces `MAX_CONNECTIONS_PER_USER = 16` per user, evicting the oldest socket sender on overflow.
- **Idle Zombie Read Timeout:** Wraps WebSocket reads in `IDLE_READ_TIMEOUT_SECS = 75` so silently dropped connections terminate cleanly and trigger offline presence + P2P/SFU voice cleanup.
- **Replay Buffer & Offline User Pruning:** Expanded `direct_tx` channel capacity to `MAX_REPLAY_BUFFER + 16` (`272`) for full `RESUME` bursts and prunes stale offline user state entries (`STALE_OFFLINE_USER_SECS = 3600`).
- **Rate Limiter Memory Bounds:** Added `RateLimiter::prune_expired` with automatic pruning when bucket count exceeds `2048`.

---

## 3. Security Audit (Threat Model T-01..T-10)

| Threat ID | Area | Verification / Hardening | Status |
| :--- | :--- | :--- | :--- |
| **T-01 / T-02** | Auth, Argon2id, anti-enumeration | Verified by `auth_integration.rs` + `RateLimiter` pruning | Verified |
| **T-03** | Keyring refresh tokens & rotation | Verified by `auth_integration.rs` + silent gateway refresh | Verified |
| **T-04** | Server-authoritative 64-bit RBAC | Verified across `communities_integration`, `sfu_voice_integration`, `video_media_integration`, `attachments_notifications_integration` | Verified |
| **T-05** | XSS, URL allowlist & CSP | Added `parseSafeMessageSegments` (`https:`/`http:`/`mailto:` only, blocks `javascript:`/`data:`/`file:`), `safeText.test.ts`, and HTTP `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer` headers | Verified |
| **T-06 / T-07** | IP privacy, Coturn & LiveKit | Verified by `voice_signaling_integration`, `sfu_voice_integration`, `video_media_integration` | Verified |
| **T-08** | Upload magic bytes & serving headers | Verified by `attachments.rs` unit tests + `attachments_notifications_integration.rs` | Verified |
| **T-09 / T-10** | Secret redaction & no `.unwrap()`/`.expect()` | Audited `crates/vox-protocol/src`, `server/src`, `apps/desktop/src-tauri/src`: zero `.unwrap()`/`.expect()` in production paths (only in `#[cfg(test)]` modules) | Verified |
| **Abuse** | Message, friend, invite, upload rate limits | Added `60/60s` on `create_message` and `20/60s` on `create_invite` (alongside `10/60s` friend requests & `20/60s` uploads), verified with `429` + `Retry-After` | Verified |

---

## 4. Known Limitations & Items Deferred to Phase 13
- Windows NSIS/MSI installer packaging, code-signing guidance, and self-hosted Docker production release bundle & operator documentation are scheduled for **Phase 13 — Release Preparation**.
- Live media end-to-end audio/video packet flow against a running Coturn + LiveKit Server instance should be smoke-tested manually during Phase 13 release validation.
