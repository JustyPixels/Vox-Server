# ADR-003: Self-Hosted Server as a Rust Modular Monolith (Axum)

- **Status:** Accepted (Phase 0 Baseline)
- **Context:** Self-hosters need a server that is easy to deploy, maintain, and upgrade on a single VPS without orchestrating a dozen microservices.
- **Decision:** Build `vox-server` as a **Rust modular monolith** using **Axum 0.8 + Tokio + Tower** (`tower-http`, `tower-governor`) and **`lettre` 0.11** for async SMTP. Organize code into strict internal domain modules (`auth`, `communities`, `channels`, `messages`, `friends`, `presence`, `signaling`, `voice`, `files`, `email`, `admin`).
- **Alternatives Considered:** Actix-web (comparable speed, less idiomatic Tower middleware composability); early microservices (unnecessary operational complexity for self-hosting).
- **Consequences:** Single server binary to deploy and test; clean module boundaries allow future extraction of signaling or presence workers if scale ever demands it.
