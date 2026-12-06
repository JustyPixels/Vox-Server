use std::time::{Duration, Instant};

use sqlx::{PgPool, postgres::PgPoolOptions};
use vox_protocol::ComponentHealth;

use crate::config::{ConfigError, ServerConfig};

#[derive(Debug, thiserror::Error)]
pub enum DbInitError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("failed to connect to PostgreSQL: {0}")]
    Connect(#[from] sqlx::Error),
}

pub async fn create_pool(config: &ServerConfig) -> Result<PgPool, DbInitError> {
    let url = config.require_database_url()?;
    let pool = PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .acquire_timeout(Duration::from_secs(config.db_connect_timeout_secs))
        .connect(url)
        .await?;
    Ok(pool)
}

pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("./migrations").run(pool).await
}

pub async fn check_health(pool: Option<&PgPool>) -> ComponentHealth {
    let Some(pool) = pool else {
        return ComponentHealth {
            status: String::from("error"),
            latency_ms: 0,
            message: Some(String::from("Database pool is not configured.")),
        };
    };

    let started = Instant::now();
    let ping = tokio::time::timeout(
        Duration::from_secs(2),
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool),
    )
    .await;

    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    match ping {
        Ok(Ok(_)) => ComponentHealth {
            status: String::from("ok"),
            latency_ms,
            message: None,
        },
        Ok(Err(err)) => {
            tracing::warn!(?err, "database readiness probe failed");
            ComponentHealth {
                status: String::from("error"),
                latency_ms,
                message: Some(String::from("PostgreSQL query failed.")),
            }
        }
        Err(_) => ComponentHealth {
            status: String::from("error"),
            latency_ms,
            message: Some(String::from("PostgreSQL readiness probe timed out.")),
        },
    }
}
