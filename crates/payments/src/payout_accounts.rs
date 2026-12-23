//! Where a payee's money is paid out: one MTN MoMo or Airtel Money number per
//! business or developer project. The network follows the number's prefix.
//!
//! - Only owners (`payouts.manage`) set it. The number's network is asked first
//!   whether it is an active account and whose name it is registered in; the
//!   name is stored and shown so the owner can confirm it is theirs.
//! - The first number applies at once (nothing has been paid out yet). A
//!   change waits `payout_account_change_delay_hours` (48 h) and every owner is
//!   emailed, so a taken-over account cannot redirect money unnoticed. Owners
//!   can cancel a pending change. Owners are emailed again when a change is
//!   cancelled and when it takes effect; each email says who acted and from
//!   which device.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use kivanta_outbox::{NewEvent, topics};
use kivanta_projects::Environment;
use kivanta_providers::{Msisdn, ProviderError, ProviderId};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{engine::Providers, settlement};

text_enum! {
    pub enum PayoutAccountStatus {
        Pending => "pending",
        Active => "active",
        Replaced => "replaced",
        Cancelled => "cancelled",
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PayoutAccount {
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    /// Masked, e.g. `256*******456`.
    pub number: String,
    /// The name the network has registered for the number.
    pub account_name: String,
    /// `mtn_momo_ug` or `airtel_money_ug`.
    pub provider: ProviderId,
    pub status: PayoutAccountStatus,
    /// When a pending change takes effect.
    pub activates_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

const COLUMNS: &str = "id, project_id,
    '256*******' || right(msisdn, 3) AS number, account_name, provider, status, activates_at, created_at";

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PayoutAccounts {
    pub active: Option<PayoutAccount>,
    /// A change waiting to take effect.
    pub pending: Option<PayoutAccount>,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct SetPayoutAccountInput {
    /// An MTN MoMo or Airtel Money number, e.g. `0772123456` or `0752123456`.
    pub phone: String,
}

/// What happened to a payout number, for the owners' email.
pub const CHANGE_REQUESTED: &str = "requested";
pub const CHANGE_CANCELLED: &str = "cancelled";
pub const CHANGE_ACTIVATED: &str = "activated";

async fn notify_owners(
    conn: &mut sqlx::PgConnection,
    organization_id: Uuid,
    payout_account_id: Uuid,
    event: &str,
    by: Option<(Uuid, &RequestContext)>,
) -> Result<()> {
    kivanta_outbox::enqueue(
        &mut *conn,
        NewEvent {
            topic: topics::PAYOUT_ACCOUNT_CHANGED,
            aggregate_type: "payout_account",
            aggregate_id: payout_account_id,
            organization_id: Some(organization_id),
            payload: json!({
                "payout_account_id": payout_account_id,
                "event": event,
                "by_user_id": by.map(|(id, _)| id),
                "ip_address": by.and_then(|(_, c)| c.ip_address.clone()),
                "user_agent": by.and_then(|(_, c)| c.user_agent.as_deref())
                    .map(|ua| ua.chars().take(300).collect::<String>()),
            }),
        },
    )
    .await?;
    Ok(())
}

async fn current(
    pool: &PgPool,
    organization_id: Uuid,
    project_id: Option<Uuid>,
) -> Result<PayoutAccounts> {
    let rows: Vec<PayoutAccount> = sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM payout_accounts
          WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2
            AND status IN ('active', 'pending')"
    ))
    .bind(organization_id)
    .bind(project_id)
    .fetch_all(pool)
    .await?;
    Ok(PayoutAccounts {
        active: rows
            .iter()
            .find(|r| r.status == PayoutAccountStatus::Active)
            .cloned(),
        pending: rows
            .iter()
            .find(|r| r.status == PayoutAccountStatus::Pending)
            .cloned(),
    })
}

pub async fn get(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Option<Uuid>,
) -> Result<PayoutAccounts> {
    access.require(Permission::PayoutsRead)?;
    settlement::ensure_payee(pool, access, project_id).await?;
    current(pool, access.organization_id, project_id).await
}

/// The network a payout number belongs to, from its prefix. MTN: 076, 077,
/// 078 and 039 (fixed-mobile); Airtel: 070, 074, 075.
fn network(msisdn: &Msisdn) -> Option<ProviderId> {
    let n = msisdn.as_str();
    if ["25676", "25677", "25678", "25639"]
        .iter()
        .any(|p| n.starts_with(p))
    {
        Some(ProviderId::MtnMomoUg)
    } else if ["25670", "25674", "25675"].iter().any(|p| n.starts_with(p)) {
        Some(ProviderId::AirtelMoneyUg)
    } else {
        None
    }
}

/// Asks the number's network who holds it: live adapter when configured,
/// else sandbox.
async fn holder_name(
    providers: &Providers,
    provider: ProviderId,
    msisdn: &Msisdn,
) -> Result<String> {
    let (name, wallet) = match provider {
        ProviderId::MtnMomoUg => ("MTN", "MTN Mobile Money"),
        ProviderId::AirtelMoneyUg => ("Airtel", "Airtel Money"),
    };
    let adapter = [Environment::Live, Environment::Sandbox]
        .into_iter()
        .find_map(|e| providers.router(e).provider(provider))
        .ok_or_else(|| {
            Error::PreconditionFailed(format!(
                "{wallet} is not set up, so the number can't be checked"
            ))
        })?;
    match adapter.account_holder(msisdn).await {
        Ok(Some(holder)) => Ok(holder.name),
        Ok(None) => Err(Error::validation(
            "phone",
            format!("is not an active {wallet} account"),
        )),
        Err(ProviderError::Timeout | ProviderError::Transport(_)) => {
            Err(Error::PreconditionFailed(format!(
                "{name} could not be reached to check the number; try again in a moment"
            )))
        }
        Err(err) => Err(Error::internal(err)),
    }
}

pub async fn set(
    pool: &PgPool,
    providers: &Providers,
    access: &MembershipAccess,
    project_id: Option<Uuid>,
    input: SetPayoutAccountInput,
    ctx: &RequestContext,
) -> Result<PayoutAccounts> {
    access.require(Permission::PayoutsManage)?;
    settlement::ensure_payee(pool, access, project_id).await?;
    let msisdn = Msisdn::parse_ug(&input.phone)
        .map_err(|_| Error::validation("phone", "must be a Ugandan mobile number"))?;
    let provider = network(&msisdn)
        .ok_or_else(|| Error::validation("phone", "must be an MTN MoMo or Airtel Money number"))?;
    let existing = current(pool, access.organization_id, project_id).await?;
    let already: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM payout_accounts
                         WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2
                           AND status = 'active' AND msisdn = $3)",
    )
    .bind(access.organization_id)
    .bind(project_id)
    .bind(msisdn.as_str())
    .fetch_one(pool)
    .await?;
    if already {
        return Err(Error::Conflict(
            "this number is already the payout number".into(),
        ));
    }
    let account_name = holder_name(providers, provider, &msisdn).await?;
    let delay = settlement::rules().payout_account_change_delay_hours;
    let first = existing.active.is_none();
    let mut tx = pool.begin().await?;
    // A new change replaces a pending one.
    sqlx::query(
        "UPDATE payout_accounts SET status = 'cancelled'
          WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2 AND status = 'pending'",
    )
    .bind(access.organization_id)
    .bind(project_id)
    .execute(&mut *tx)
    .await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO payout_accounts (id, organization_id, project_id, msisdn, account_name,
                status, activates_at, created_by, provider)
         VALUES ($1, $2, $3, $4, $5, $6, now() + make_interval(hours => $7), $8, $9)",
    )
    .bind(id)
    .bind(access.organization_id)
    .bind(project_id)
    .bind(msisdn.as_str())
    .bind(&account_name)
    .bind(if first { "active" } else { "pending" })
    .bind(if first {
        0
    } else {
        i32::try_from(delay).unwrap_or(48)
    })
    .bind(access.user_id)
    .bind(provider)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::PAYOUT_ACCOUNT_SET)
            .organization(access.organization_id)
            .target("payout_account", id)
            .context(ctx)
            .metadata(json!({
                "project_id": project_id,
                "number": format!("256*******{}", &msisdn.as_str()[9..]),
                "provider": provider,
                "takes_effect": if first { "now".to_owned() } else { format!("in {delay} hours") },
            })),
    )
    .await?;
    notify_owners(
        &mut tx,
        access.organization_id,
        id,
        CHANGE_REQUESTED,
        Some((access.user_id, ctx)),
    )
    .await?;
    tx.commit().await?;
    current(pool, access.organization_id, project_id).await
}

/// Cancels a change that has not taken effect yet.
pub async fn cancel_pending(
    pool: &PgPool,
    access: &MembershipAccess,
    project_id: Option<Uuid>,
    ctx: &RequestContext,
) -> Result<PayoutAccounts> {
    access.require(Permission::PayoutsManage)?;
    settlement::ensure_payee(pool, access, project_id).await?;
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "UPDATE payout_accounts SET status = 'cancelled'
          WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2 AND status = 'pending'
        RETURNING id",
    )
    .bind(access.organization_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound("pending payout number change"))?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::PAYOUT_ACCOUNT_CHANGE_CANCELLED)
            .organization(access.organization_id)
            .target("payout_account", id)
            .context(ctx),
    )
    .await?;
    notify_owners(
        &mut tx,
        access.organization_id,
        id,
        CHANGE_CANCELLED,
        Some((access.user_id, ctx)),
    )
    .await?;
    tx.commit().await?;
    current(pool, access.organization_id, project_id).await
}

/// Worker job: pending numbers whose wait is over replace the active one.
pub async fn activate_due(pool: &PgPool) -> Result<u64> {
    let mut tx = pool.begin().await?;
    let due: Vec<(Uuid, Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, organization_id, project_id FROM payout_accounts
          WHERE status = 'pending' AND activates_at <= now()
          FOR UPDATE SKIP LOCKED",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (id, organization_id, project_id) in &due {
        sqlx::query(
            "UPDATE payout_accounts SET status = 'replaced'
              WHERE organization_id = $1 AND project_id IS NOT DISTINCT FROM $2 AND status = 'active'",
        )
        .bind(organization_id)
        .bind(project_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE payout_accounts SET status = 'active' WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        kivanta_audit::record(
            &mut *tx,
            &AuditEvent::by_system(actions::PAYOUT_ACCOUNT_ACTIVATED)
                .organization(*organization_id)
                .target("payout_account", *id),
        )
        .await?;
        notify_owners(&mut tx, *organization_id, *id, CHANGE_ACTIVATED, None).await?;
    }
    tx.commit().await?;
    Ok(u64::try_from(due.len()).unwrap_or(0))
}

/// Everything the "payout number changed" email needs.
#[derive(Debug, Clone)]
pub struct ChangeEmail {
    pub organization_name: String,
    pub organization_kind: String,
    pub project_name: Option<String>,
    /// Masked number.
    pub number: String,
    pub account_name: String,
    pub status: PayoutAccountStatus,
    pub activates_at: DateTime<Utc>,
    /// Active owners: `(email, full name)`.
    pub recipients: Vec<(String, String)>,
}

pub async fn change_email(pool: &PgPool, id: Uuid) -> Result<Option<ChangeEmail>> {
    type Row = (
        Uuid,
        String,
        String,
        Option<String>,
        String,
        String,
        PayoutAccountStatus,
        DateTime<Utc>,
    );
    let row: Option<Row> = sqlx::query_as(
        "SELECT o.id, o.name, o.kind, p.name, '256*******' || right(a.msisdn, 3),
                a.account_name, a.status, a.activates_at
           FROM payout_accounts a JOIN organizations o ON o.id = a.organization_id
           LEFT JOIN projects p ON p.id = a.project_id
          WHERE a.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some((
        org_id,
        organization_name,
        organization_kind,
        project_name,
        number,
        account_name,
        status,
        activates_at,
    )) = row
    else {
        return Ok(None);
    };
    let recipients = sqlx::query_as(
        "SELECT u.email, u.full_name FROM organization_members m
           JOIN users u ON u.id = m.user_id JOIN roles r ON r.id = m.role_id
          WHERE m.organization_id = $1 AND m.status = 'active' AND r.key = 'org_owner'",
    )
    .bind(org_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(ChangeEmail {
        organization_name,
        organization_kind,
        project_name,
        number,
        account_name,
        status,
        activates_at,
        recipients,
    }))
}
