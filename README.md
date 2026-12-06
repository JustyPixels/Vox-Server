<div align="center">
  <img src="docs/assets/vox-logo.svg" alt="Vox Server Logo" width="96" height="96" />
  <h1>Vox Server</h1>
  <p><strong>Self-hosted modular Rust backend for Vox (Axum, PostgreSQL 17, LiveKit SFU, Coturn, Caddy).</strong></p>
  <p>
    <a href="https://justypixels.github.io/Vox/"><img src="https://img.shields.io/badge/Website-justypixels.github.io%2FVox-14b8a6?style=for-the-badge" alt="Website" /></a>
    <a href="https://github.com/JustyPixels/Vox"><img src="https://img.shields.io/badge/Desktop_Client-JustyPixels%2FVox-0f172a?style=for-the-badge&logo=github" alt="Vox Desktop" /></a>
    <a href="https://github.com/JustyPixels/Vox-Server/releases/tag/v0.1.0"><img src="https://img.shields.io/badge/Release-v0.1.0-0f766e?style=for-the-badge" alt="Release v0.1.0" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-0f766e?style=for-the-badge" alt="MIT License" /></a>
    <a href="https://ko-fi.com/justypixels"><img src="https://img.shields.io/badge/Support-Ko--fi-ff5e5b?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Support on Ko-fi" /></a>
  </p>
</div>

<hr />

## Quick Self-Host Deployment (Docker Compose)

`ash
git clone https://github.com/JustyPixels/Vox-Server.git
cd Vox-Server/infrastructure/docker
cp .env.example .env && chmod 600 .env
# Populate secrets (openssl rand -base64 32 / openssl rand -hex 32)
docker compose up -d --build
curl -fsS https://vox.example.com/health/ready
`

## Documentation

- [Administrator Guide](docs/deployment/admin-guide.md)
- [Backup &amp; Restore Guide](docs/deployment/backup-restore-guide.md)
- [Troubleshooting Guide](docs/deployment/troubleshooting-guide.md)
- [Configuration Reference](docs/deployment/configuration-guide.md)
- [Threat Model](docs/security/threat-model.md) · [Contributing](CONTRIBUTING.md) · [Security Policy](SECURITY.md)

---

<div align="center">
  <p>Need the Windows desktop client? Head to <a href="https://github.com/JustyPixels/Vox"><strong>JustyPixels/Vox</strong></a>.</p>
  <a href="https://ko-fi.com/justypixels">
    <img src="https://img.shields.io/badge/Support_on-Ko--fi-ff5e5b?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Support on Ko-fi" />
  </a>
</div>
