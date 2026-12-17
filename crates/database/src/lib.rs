//! Database access foundation.
//!
//! - One shared [`PgPool`] per process, created by [`connect`].
//! - Migrations live in `/migrations` and are embedded into binaries via [`MIGRATOR`].
//! - Queries use SQLx's runtime-checked API (`query_as::<_, T>`); correctness is
//!   proven by integration tests against a real database, which keeps builds
//!   independent of a live database or an offline query cache.
//! - Every session runs in UTC.

use kivanta_config::DatabaseConfig;
use sqlx::{Executor, postgres::PgPoolOptions};

pub use sqlx::{PgPool, Postgres, Transaction};

/// All migrations in `/migrations`, embedded at compile time.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

pub async fn connect(config: &DatabaseConfig) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(config.max_connections)
        .min_connections(config.min_connections)
        .acquire_timeout(config.acquire_timeout)
        .after_connect(|conn, _meta| {
            Box::pin(async move {
                conn.execute("SET TIME ZONE 'UTC'").await?;
                Ok(())
            })
        })
        .connect(config.url.expose())
        .await
}

pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    MIGRATOR.run(pool).await
}

/// Cheap connectivity check used by readiness probes.
pub async fn ping(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT 1").execute(pool).await.map(|_| ())
}

/// Returns true when every embedded migration has been applied successfully.
pub async fn migrations_current(pool: &PgPool) -> Result<bool, sqlx::Error> {
    let applied: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success")
        .fetch_one(pool)
        .await?;
    Ok(applied as usize >= MIGRATOR.iter().count())
}
