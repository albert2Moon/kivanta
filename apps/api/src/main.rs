use std::{net::SocketAddr, sync::Arc};

use anyhow::Context;
use kivanta_api::{AppState, build_router, openapi};
use kivanta_config::ApiConfig;
use kivanta_payments::provider_credentials::ProviderRegistry;
use tokio::net::TcpListener;

const USAGE: &str = "usage: kivanta-api [serve | migrate | openapi | grant-platform-role <email> <role> | reset-mfa <email>]";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("serve");

    // Printing the spec needs no configuration or database.
    if command == "openapi" {
        println!("{}", openapi::spec_json());
        return Ok(());
    }

    kivanta_config::load_dotenv();
    let config = ApiConfig::from_env().context("invalid configuration")?;
    kivanta_observability::init_tracing(&config.log);
    let pool = kivanta_database::connect(&config.database)
        .await
        .context("connecting to database")?;

    match command {
        "serve" => serve(config, pool).await,
        "migrate" => {
            kivanta_database::migrate(&pool)
                .await
                .context("running migrations")?;
            tracing::info!("migrations applied");
            seal_legacy_webhook_secrets(&config, &pool).await
        }
        "grant-platform-role" => {
            let (Some(email), Some(role)) = (args.get(1), args.get(2)) else {
                anyhow::bail!(USAGE);
            };
            grant_platform_role(&pool, email, role).await
        }
        "reset-mfa" => {
            let Some(email) = args.get(1) else {
                anyhow::bail!(USAGE);
            };
            reset_mfa(&pool, email).await
        }
        _ => anyhow::bail!(USAGE),
    }
}

async fn serve(config: ApiConfig, pool: kivanta_database::PgPool) -> anyhow::Result<()> {
    if config.run_migrations {
        kivanta_database::migrate(&pool)
            .await
            .context("running migrations")?;
        tracing::info!("migrations applied");
    }
    seal_legacy_webhook_secrets(&config, &pool).await?;
    let addr = config.bind_addr;
    // Provider credentials: stored in Control (encrypted) or the environment file.
    // Re-read every 10 seconds so a change in Control reaches every API instance.
    let registry = Arc::new(ProviderRegistry::new(kivanta_webhooks::SecretsKey::new(
        config.secrets_key.expose(),
    )));
    registry
        .refresh(&pool)
        .await
        .context("loading provider credentials")?;
    tokio::spawn({
        let (registry, pool) = (registry.clone(), pool.clone());
        async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                match registry.refresh(&pool).await {
                    Ok(true) => tracing::info!("provider credentials reloaded"),
                    Ok(false) => {}
                    Err(err) => {
                        tracing::error!(error = ?err, "reloading provider credentials failed")
                    }
                }
            }
        }
    });
    let app = build_router(AppState::new(pool.clone(), config).with_registry(registry));
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!(%addr, "kivanta-api listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .context("server error")?;
    pool.close().await;
    tracing::info!("kivanta-api stopped");
    Ok(())
}

/// Encrypts webhook secrets stored before encryption at rest existed.
async fn seal_legacy_webhook_secrets(
    config: &ApiConfig,
    pool: &kivanta_database::PgPool,
) -> anyhow::Result<()> {
    let key = kivanta_webhooks::SecretsKey::new(config.secrets_key.expose());
    let sealed = kivanta_payments::endpoints::seal_legacy_secrets(pool, &key)
        .await
        .context("encrypting stored webhook secrets")?;
    if sealed > 0 {
        tracing::info!(sealed, "encrypted stored webhook secrets");
    }
    Ok(())
}

/// Recovery helper: turns two-factor sign-in off for a user who lost their
/// phone and recovery codes, and signs them out everywhere. Run from a trusted
/// shell only, after confirming who is asking.
async fn reset_mfa(pool: &kivanta_database::PgPool, email: &str) -> anyhow::Result<()> {
    let email = kivanta_core::validation::normalize_email(email);
    let mut tx = pool.begin().await?;
    let user_id: Option<uuid::Uuid> = sqlx::query_scalar(
        "UPDATE users SET totp_secret = NULL, totp_pending_secret = NULL, totp_enabled_at = NULL,
                totp_last_step = NULL WHERE email = $1 RETURNING id",
    )
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await?;
    let user_id = user_id.context("no user with that email")?;
    sqlx::query("DELETE FROM user_recovery_codes WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE sessions SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    kivanta_audit::record(
        &mut *tx,
        &kivanta_audit::AuditEvent::by_system(kivanta_audit::actions::USER_MFA_DISABLED)
            .target("user", user_id)
            .metadata(serde_json::json!({ "via": "cli" })),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(%user_id, "two-factor sign-in reset");
    Ok(())
}

/// Bootstrap helper: grants a platform role (e.g. `platform_super_admin`) to an
/// existing user. Run from a trusted shell only.
async fn grant_platform_role(
    pool: &kivanta_database::PgPool,
    email: &str,
    role: &str,
) -> anyhow::Result<()> {
    let email = kivanta_core::validation::normalize_email(email);
    let user_id: Option<uuid::Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(pool)
        .await?;
    let user_id = user_id.context("no user with that email")?;
    let role_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM roles WHERE key = $1 AND scope = 'platform')",
    )
    .bind(role)
    .fetch_one(pool)
    .await?;
    anyhow::ensure!(role_exists, "unknown platform role {role:?}");
    kivanta_access::grant_platform_role(pool, user_id, role, None).await?;
    kivanta_audit::record(
        pool,
        &kivanta_audit::AuditEvent::by_system("platform.role_granted")
            .target("user", user_id)
            .metadata(serde_json::json!({ "role": role, "via": "cli" })),
    )
    .await?;
    println!("granted {role} to {email}");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}
