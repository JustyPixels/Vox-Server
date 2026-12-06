use serde_json::Value;
use sqlx::PgPool;

pub struct ServerConfigRepository;

impl ServerConfigRepository {
    pub async fn get(pool: &PgPool, key: &str) -> Result<Option<Value>, sqlx::Error> {
        sqlx::query_scalar::<_, Value>("SELECT value FROM server_config WHERE key = $1")
            .bind(key)
            .fetch_optional(pool)
            .await
    }

    pub async fn upsert(pool: &PgPool, key: &str, value: &Value) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            INSERT INTO server_config (key, value, updated_at)
            VALUES ($1, $2, NOW())
            ON CONFLICT (key)
            DO UPDATE SET value = EXCLUDED.value, updated_at = NOW()
            "#,
        )
        .bind(key)
        .bind(value)
        .execute(pool)
        .await?;
        Ok(())
    }
}
