# Technology Selection & Comparison Matrix

> **Document Status:** Phase 0 Research (Not Yet Implemented).
> **Note:** Version numbers and license types reflect verified research from official project documentation and crates/npm ecosystems. Architectural suitability conclusions are Phase 0 engineering recommendations.

---

## 1. Desktop Application Stack

| Layer | Candidate Options | Selected | License | Why Selected |
| :--- | :--- | :--- | :--- | :--- |
| **Desktop Framework** | **Tauri v2**, Electron, Iced/Slint (pure Rust GUI) | **Tauri v2** | MIT / Apache 2.0 | Native Rust backend + small binary/RAM footprint vs Electron; vastly richer text/media/accessibility UI ecosystem than pure-Rust GUIs; deny-by-default v2 capabilities. |
| **Frontend Framework** | **React 19**, Svelte 5 (Runes), SolidJS | **React 19 + TS** | MIT | Unmatched accessible headless UI primitives (Radix UI), mature list virtualization (`@tanstack/react-virtual`), and high AI-assisted maintainability. *(Svelte 5 is the documented runner-up; see ADR-002).* |
| **Styling System** | **Tailwind CSS v4**, CSS Modules, Panda CSS | **Tailwind CSS v4** | MIT | CSS-first `@theme` design tokens, zero-runtime overhead, fast Vite Rust engine, clean dark/light theme support. |
| **UI Primitives** | **Radix UI Primitives**, Headless UI, custom | **Radix UI** | MIT | Battle-tested keyboard navigation, focus trapping, ARIA roles for modals, context menus, tooltips, and dropdowns. |
| **Client State** | **Zustand**, Redux Toolkit, Jotai | **Zustand** | MIT | Minimal boilerplate, fine-grained selectors to avoid chat re-renders, clean integration with Tauri IPC event listeners. |
| **Client Local Cache** | **SQLite (WAL via `sqlx`)**, IndexedDB | **SQLite (WAL)** | Public Domain | Owned by Rust backend; survives WebView cache clears; fast offline message & channel queries. |
| **Client Secret Store** | **`keyring` crate**, `tauri-plugin-stronghold`, `tauri-plugin-store` | **`keyring` crate** | MIT / Apache 2.0 | Native Windows Credential Manager / macOS Keychain / Linux Secret Service without requiring a separate master password. |
| **IPC Type Safety** | **`tauri-specta`**, manual TS types | **`tauri-specta`** | MIT | Generates TypeScript types directly from Rust `#[derive(Type)]` structs in `vox-protocol`. |

---

## 2. Self-Hosted Server Stack

| Layer | Candidate Options | Selected | License | Why Selected |
| :--- | :--- | :--- | :--- | :--- |
| **Web / WS Framework** | **Axum 0.8**, Actix-web, Rocket | **Axum 0.8** | MIT | Built on Tokio/Hyper/Tower; clean extractors, composable Tower middleware (`tower-http`, `tower-governor`), standard `Send + Sync` async ergonomics. |
| **Database** | **PostgreSQL 17**, SQLite (server), MySQL/MariaDB | **PostgreSQL 17** | PostgreSQL License | Native `UUID`, `TIMESTAMPTZ`, `JSONB`, MVCC concurrency, full-text search, `sqlx` compile-time checks, reliable `pg_dump` backups. |
| **DB Access & Migrations** | **`sqlx` 0.8**, Diesel, SeaORM | **`sqlx` 0.8** | MIT / Apache 2.0 | Async-native, compile-time SQL verification, built-in `sqlx migrate` CLI and embedded migrations. |
| **Primary Key Format** | **UUIDv7 (RFC 9562)**, Snowflake IDs, UUIDv4 | **UUIDv7** | Standard | Time-ordered (48-bit ms timestamp) for B-tree locality and keyset pagination; zero node-ID coordination required. |
| **Password Hashing** | **`argon2` (Argon2id)**, bcrypt, scrypt | **`argon2` (Argon2id)** | MIT / Apache 2.0 | OWASP primary recommendation; memory-hard resistance against GPU/ASIC cracking. |
| **Email / SMTP** | **`lettre` 0.11**, custom SMTP, external API | **`lettre` 0.11** | MIT | Mature async Rust mailer supporting STARTTLS/TLS via `rustls` with zero external SaaS dependency. |
| **Structured Logging** | **`tracing` + `tracing-subscriber`**, `log` | **`tracing`** | MIT | Async-aware spans, structured JSON/text output, easy field redaction. |

---

## 3. Real-Time Media & Deployment Stack

| Layer | Candidate Options | Selected | License | Why Selected |
| :--- | :--- | :--- | :--- | :--- |
| **SFU (Group Media)** | **LiveKit Server**, mediasoup, `str0m`, `webrtc-rs`, Janus | **LiveKit Server** | Apache 2.0 | Mature Go SFU, single-node mode (no Redis), simulcast/active speaker, official `livekit-api` Rust crate for server-side token minting. |
| **STUN / TURN (P2P)** | **Coturn**, LiveKit built-in TURN, Pion TURN | **Coturn** | BSD-3-Clause | Verified that LiveKit's built-in TURN cannot serve standalone P2P calls; Coturn supports stateless ephemeral HMAC-SHA1 credentials (`use-auth-secret`). |
| **Reverse Proxy & TLS** | **Caddy**, Nginx, Traefik | **Caddy** | Apache 2.0 | Automatic HTTPS/WSS certificates with minimal `Caddyfile` config for non-expert self-hosters. |
| **Containerization** | **Docker Compose**, Kubernetes, bare-metal only | **Docker Compose** | Apache 2.0 | Single-command self-hosted deployment (`caddy`, `vox-server`, `postgres`, `livekit`, `coturn`); bare-metal `systemd` documented as alternative. |
| **Testing & CI** | `cargo test`, `cargo-nextest`, Vitest, Playwright, GitHub Actions | **All of the above** | MIT / Apache 2.0 | Covers Rust unit/integration tests, frontend unit tests, and end-to-end UI workflows. |
