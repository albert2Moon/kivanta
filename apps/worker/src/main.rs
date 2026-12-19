//! Kivanta worker.
//!
//! Runs independently of the API and of any browser request:
//! - **outbox processor**: delivers events written transactionally by the API,
//! - **payments**: checks pending payments with their provider and sends webhooks,
//! - **messages**: sends queued SMS and email to the provider,
//! - **risk**: raises risk flags on payments for staff review,
//! - **scheduler**: periodic maintenance (session cleanup),
//! - **health server** (optional): `/health` and `/ready` for orchestrators.
//!
//! Several replicas may run concurrently; event claiming uses
//! `FOR UPDATE SKIP LOCKED` and scheduled jobs are idempotent.

mod emails;
mod handlers;
mod health;
mod messages;
mod payments;
mod processor;
mod scheduler;

use std::sync::Arc;

use anyhow::Context;
use kivanta_config::WorkerConfig;
use kivanta_payments::provider_credentials::ProviderRegistry;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    kivanta_config::load_dotenv();
    let config = WorkerConfig::from_env().context("invalid configuration")?;
    kivanta_observability::init_tracing(&config.log);
    let pool = kivanta_database::connect(&config.database)
        .await
        .context("connecting to database")?;
    // Migrations are applied by the API release step; wait briefly for them
    // instead of failing when both start together.
    let mut waited = 0;
    while !kivanta_database::migrations_current(&pool)
        .await
        .unwrap_or(false)
    {
        anyhow::ensure!(
            waited < 60,
            "database migrations are not up to date; run `kivanta-api migrate` first"
        );
        if waited == 0 {
            tracing::warn!("waiting for database migrations to be applied");
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        waited += 2;
    }

    let shutdown = CancellationToken::new();
    // Provider credentials from Control (encrypted) or the environment file,
    // re-read every 10 seconds so changes apply without a restart.
    let providers = Arc::new(ProviderRegistry::new(kivanta_webhooks::SecretsKey::new(
        config.secrets_key.expose(),
    )));
    providers
        .refresh(&pool)
        .await
        .context("loading provider credentials")?;
    let registry = Arc::new(
        handlers::Registry::new(&config, pool.clone(), providers.clone())
            .context("configuring email delivery")?,
    );
    tracing::info!(worker_id = %config.worker_id, topics = ?registry.topics(), "kivanta-worker starting");

    let mut tasks = tokio::task::JoinSet::new();
    tasks.spawn(processor::run(
        pool.clone(),
        config.clone(),
        registry,
        shutdown.clone(),
    ));
    tasks.spawn(scheduler::run(
        pool.clone(),
        config.clone(),
        shutdown.clone(),
    ));
    tasks.spawn(refresh_providers(
        pool.clone(),
        providers.clone(),
        shutdown.clone(),
    ));
    tasks.spawn(payments::reconcile(
        pool.clone(),
        config.clone(),
        providers.clone(),
        shutdown.clone(),
    ));
    tasks.spawn(scheduler::risk(pool.clone(), shutdown.clone()));
    tasks.spawn(scheduler::settlement(
        pool.clone(),
        providers.clone(),
        shutdown.clone(),
    ));
    tasks.spawn(messages::run(
        pool.clone(),
        config.clone(),
        messages::Senders::new(&config, providers.clone())?,
        shutdown.clone(),
    ));
    tasks.spawn(payments::deliver(
        pool.clone(),
        config.clone(),
        shutdown.clone(),
    ));
    if let Some(addr) = config.health_addr {
        tasks.spawn(health::serve(addr, pool.clone(), shutdown.clone()));
    }

    shutdown_signal().await;
    tracing::info!("shutdown requested; finishing in-flight work");
    shutdown.cancel();
    while let Some(result) = tasks.join_next().await {
        if let Ok(Err(err)) = result {
            tracing::error!(error = ?err, "worker task failed");
        }
    }
    pool.close().await;
    tracing::info!("kivanta-worker stopped");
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
}

async fn refresh_providers(
    pool: kivanta_database::PgPool,
    providers: Arc<ProviderRegistry>,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return Ok(()),
            () = tokio::time::sleep(std::time::Duration::from_secs(10)) => {}
        }
        match providers.refresh(&pool).await {
            Ok(true) => tracing::info!("provider credentials reloaded"),
            Ok(false) => {}
            Err(err) => tracing::error!(error = ?err, "reloading provider credentials failed"),
        }
    }
}
