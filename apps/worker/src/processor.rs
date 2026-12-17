use std::sync::Arc;

use kivanta_config::WorkerConfig;
use kivanta_database::PgPool;
use kivanta_outbox::FailureOutcome;
use tokio_util::sync::CancellationToken;

use crate::handlers::Registry;

/// Claims and processes outbox events until shutdown. A failing handler never
/// stops the loop; the event is retried with backoff and eventually marked dead.
pub async fn run(
    pool: PgPool,
    config: WorkerConfig,
    registry: Arc<Registry>,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    loop {
        if shutdown.is_cancelled() {
            return Ok(());
        }
        let processed = match process_batch(&pool, &config, &registry).await {
            Ok(n) => n,
            Err(err) => {
                tracing::error!(error = ?err, "outbox batch failed");
                0
            }
        };
        // Drain quickly while there is work; otherwise wait for the poll interval.
        if processed == 0 {
            tokio::select! {
                () = shutdown.cancelled() => return Ok(()),
                () = tokio::time::sleep(config.poll_interval) => {}
            }
        }
    }
}

async fn process_batch(
    pool: &PgPool,
    config: &WorkerConfig,
    registry: &Registry,
) -> anyhow::Result<usize> {
    let events =
        kivanta_outbox::claim_batch(pool, &config.worker_id, config.batch_size, config.lease)
            .await?;
    let count = events.len();
    for event in events {
        let span = tracing::info_span!("outbox_event", id = %event.id, topic = %event.topic, attempt = event.attempts);
        let _guard = span.enter();
        match registry.dispatch(&event).await {
            Ok(()) => {
                if !kivanta_outbox::mark_completed(pool, event.id, &config.worker_id).await? {
                    tracing::warn!("lease lost before completion; another worker owns the event");
                }
            }
            Err(err) => {
                let outcome = kivanta_outbox::mark_failed(
                    pool,
                    &event,
                    &config.worker_id,
                    &format!("{err:#}"),
                )
                .await?;
                match outcome {
                    FailureOutcome::RetryScheduled { delay } => {
                        tracing::warn!(error = %err, retry_in_secs = delay.as_secs(), "handler failed; retry scheduled")
                    }
                    FailureOutcome::Dead => {
                        tracing::error!(error = %err, "handler failed permanently; event is dead")
                    }
                    FailureOutcome::LeaseLost => {
                        tracing::warn!("lease lost while recording failure")
                    }
                }
            }
        }
    }
    Ok(count)
}
