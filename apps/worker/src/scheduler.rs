//! Periodic maintenance jobs. Each job is idempotent and safe to run on several
//! replicas at once: session and token clean-up, and monthly Kivanta invoices.

use std::time::Duration;

use kivanta_config::WorkerConfig;
use kivanta_database::PgPool;
use tokio_util::sync::CancellationToken;

const SESSION_PURGE_EVERY: Duration = Duration::from_secs(3600);

pub async fn run(
    pool: PgPool,
    config: WorkerConfig,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let mut interval = tokio::time::interval(SESSION_PURGE_EVERY);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return Ok(()),
            _ = interval.tick() => {
                match kivanta_identity::sessions::purge_expired(&pool, config.session_retention).await {
                    Ok(n) => tracing::info!(deleted = n, "purged expired sessions"),
                    Err(err) => tracing::error!(error = ?err, "session purge failed"),
                }
                match pool.acquire().await {
                    Ok(mut conn) => match kivanta_identity::user_tokens::purge_expired(&mut conn).await {
                        Ok(n) => tracing::info!(deleted = n, "purged expired email tokens"),
                        Err(err) => tracing::error!(error = ?err, "email token purge failed"),
                    },
                    Err(err) => tracing::error!(error = ?err, "email token purge failed"),
                }
                match kivanta_identity::email_change::purge_expired(&pool).await {
                    Ok(p) if p == kivanta_identity::email_change::EmailChangePurge::default() => {}
                    Ok(p) => tracing::info!(expired = p.expired, deleted = p.deleted, "cleaned up email changes"),
                    Err(err) => tracing::error!(error = ?err, "email change clean-up failed"),
                }
                match kivanta_organizations::invitations::clear_stale_tokens(&pool).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(cleared = n, "cleared stale invitation links"),
                    Err(err) => tracing::error!(error = ?err, "invitation clean-up failed"),
                }
                match kivanta_outbox::purge_processed(&pool).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(deleted = n, "purged old outbox events"),
                    Err(err) => tracing::error!(error = ?err, "outbox purge failed"),
                }
                match kivanta_payments::plan_limits::purge_request_logs(&pool).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(deleted = n, "purged old request logs"),
                    Err(err) => tracing::error!(error = ?err, "request log purge failed"),
                }
                // Hourly, so the month's invoices appear within an hour of it starting.
                match kivanta_payments::billing::issue_due(&pool, kivanta_payments::billing::kampala_today()).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(issued = n, "issued monthly Kivanta invoices"),
                    Err(err) => tracing::error!(error = ?err, "issuing monthly invoices failed"),
                }
                match kivanta_payments::plan_limits::grant_included_sms(&pool, kivanta_payments::billing::kampala_today()).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(organizations = n, "granted included SMS credits for the month"),
                    Err(err) => tracing::error!(error = ?err, "granting included SMS credits failed"),
                }
                match kivanta_payments::overdue::run(&pool, kivanta_payments::billing::kampala_today()).await {
                    Ok(s) if s == Default::default() => {}
                    Ok(s) => tracing::info!(reminders = s.reminders, held = s.held, released = s.released, "billing reminders and holds"),
                    Err(err) => tracing::error!(error = ?err, "billing reminders and holds failed"),
                }
                // Hourly: each automatic reminder goes once, from 09:00 Kampala time.
                match kivanta_payments::invoice_reminders::run_due(&pool, chrono::Utc::now(), &config.email.app_base_url).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(sent = n, "invoice reminders sent to customers"),
                    Err(err) => tracing::error!(error = ?err, "invoice reminders failed"),
                }
            }
        }
    }
}

const RISK_SCAN_EVERY: Duration = Duration::from_secs(300);

/// Raises risk flags for staff review. Flags never block payments.
pub async fn risk(pool: PgPool, shutdown: CancellationToken) -> anyhow::Result<()> {
    let mut interval = tokio::time::interval(RISK_SCAN_EVERY);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return Ok(()),
            _ = interval.tick() => match kivanta_payments::risk::scan(&pool).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(raised = n, "risk flags raised"),
                Err(err) => tracing::error!(error = ?err, "risk scan failed"),
            },
        }
    }
}

const SETTLEMENT_EVERY: Duration = Duration::from_secs(60);

/// Makes held money available once its holding period ends, and applies
/// payout number changes whose 48-hour wait is over.
/// Settlement every minute: releases held money, applies payout number
/// changes, queues the daily scheduled payouts, sends and follows payouts, and
/// reconciles the previous day once a day.
pub async fn settlement(
    pool: PgPool,
    providers: std::sync::Arc<kivanta_payments::provider_credentials::ProviderRegistry>,
    shutdown: CancellationToken,
) -> anyhow::Result<()> {
    let mut interval = tokio::time::interval(SETTLEMENT_EVERY);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return Ok(()),
            _ = interval.tick() => {
                match kivanta_payments::settlement::release_due(&pool).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(released = n, "held collections made available"),
                    Err(err) => tracing::error!(error = ?err, "releasing held collections failed"),
                }
                match kivanta_payments::payout_accounts::activate_due(&pool).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(activated = n, "payout number changes applied"),
                    Err(err) => tracing::error!(error = ?err, "applying payout number changes failed"),
                }
                match kivanta_payments::exports::expire_due(&pool).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(expired = n, "old data exports deleted"),
                    Err(err) => tracing::error!(error = ?err, "deleting old data exports failed"),
                }
                match kivanta_payments::payouts::schedule_due(&pool, chrono::Utc::now()).await {
                    Ok(0) => {}
                    Ok(n) => tracing::info!(queued = n, "scheduled payouts queued"),
                    Err(err) => tracing::error!(error = ?err, "queuing scheduled payouts failed"),
                }
                let snapshot = providers.snapshot();
                match kivanta_payments::payouts::process(&pool, |e, p| snapshot.payouts_for(e, p)).await {
                    Ok(s) if s == kivanta_payments::payouts::ProcessSummary::default() => {}
                    Ok(s) => tracing::info!(sent = s.sent, succeeded = s.succeeded, failed = s.failed, review = s.review, "payouts processed"),
                    Err(err) => tracing::error!(error = ?err, "processing payouts failed"),
                }
                match kivanta_payments::refunds::process(&pool, |e, p| snapshot.payouts_for(e, p)).await {
                    Ok(s) if s == kivanta_payments::refunds::ProcessSummary::default() => {}
                    Ok(s) => tracing::info!(sent = s.sent, succeeded = s.succeeded, failed = s.failed, review = s.review, "refunds processed"),
                    Err(err) => tracing::error!(error = ?err, "processing refunds failed"),
                }
                match kivanta_payments::reconciliation::run_due(&pool, chrono::Utc::now(), |e| {
                    kivanta_payments::reconciliation::adapters(&snapshot, e)
                })
                .await
                {
                    Ok(runs) => {
                        for r in runs {
                            tracing::info!(environment = %r.environment, day = %r.run_date, status = %r.status, "reconciliation finished");
                        }
                    }
                    Err(err) => tracing::error!(error = ?err, "reconciliation failed"),
                }
            }
        }
    }
}
