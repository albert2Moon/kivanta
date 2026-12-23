//! Audit logging.
//!
//! Security-relevant actions are recorded in `audit_logs`, which the database makes
//! append-only. Record audit entries inside the same transaction as the change they
//! describe so that the log can never disagree with the data.
//!
//! Metadata must never contain secrets, tokens, passwords or full payment details.

use chrono::{DateTime, Utc};
use kivanta_core::{RequestContext, Result, text_enum};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

text_enum! {
    /// Who performed an audited action.
    pub enum ActorType {
        User => "user",
        ApiCredential => "api_credential",
        System => "system",
    }
}

/// Well-known audit actions. Format: `<domain>.<verb>`.
pub mod actions {
    pub const USER_REGISTERED: &str = "user.registered";
    pub const USER_LOGGED_IN: &str = "user.logged_in";
    pub const USER_LOGIN_FAILED: &str = "user.login_failed";
    pub const USER_LOGGED_OUT: &str = "user.logged_out";
    pub const USER_NOTIFICATIONS_UPDATED: &str = "user.notifications_updated";
    pub const USER_MFA_ENABLED: &str = "user.mfa_enabled";
    pub const USER_MFA_DISABLED: &str = "user.mfa_disabled";
    pub const USER_MFA_FAILED: &str = "user.mfa_failed";
    pub const USER_RECOVERY_CODE_USED: &str = "user.recovery_code_used";
    pub const USER_EMAIL_VERIFIED: &str = "user.email_verified";
    pub const USER_PASSWORD_RESET_REQUESTED: &str = "user.password_reset_requested";
    pub const USER_PASSWORD_RESET: &str = "user.password_reset";
    pub const USER_PASSWORD_CHANGED: &str = "user.password_changed";
    pub const USER_EMAIL_CHANGE_REQUESTED: &str = "user.email_change_requested";
    pub const USER_EMAIL_CHANGE_CANCELLED: &str = "user.email_change_cancelled";
    pub const USER_EMAIL_CHANGED: &str = "user.email_changed";
    pub const USER_EXPORT_REQUESTED: &str = "user.export_requested";
    pub const USER_EXPORT_DOWNLOADED: &str = "user.export_downloaded";
    pub const USER_CLOSED: &str = "user.closed";
    pub const ORGANIZATION_EXPORT_REQUESTED: &str = "organization.export_requested";
    pub const ORGANIZATION_EXPORT_DOWNLOADED: &str = "organization.export_downloaded";
    pub const ORGANIZATION_CLOSED: &str = "organization.closed";
    pub const USER_PROFILE_UPDATED: &str = "user.profile_updated";
    pub const USER_SESSION_REVOKED: &str = "user.session_revoked";
    pub const ORGANIZATION_CREATED: &str = "organization.created";
    pub const PROJECT_CREATED: &str = "project.created";
    pub const API_KEY_CREATED: &str = "api_key.created";
    pub const API_KEY_REVOKED: &str = "api_key.revoked";
    pub const ONBOARDING_COMPLETED: &str = "onboarding.completed";
    pub const MEMBER_INVITED: &str = "member.invited";
    pub const MEMBER_INVITATION_RESENT: &str = "member.invitation_resent";
    pub const MEMBER_INVITATION_REVOKED: &str = "member.invitation_revoked";
    pub const MEMBER_JOINED: &str = "member.joined";
    pub const MEMBER_ROLE_CHANGED: &str = "member.role_changed";
    pub const MEMBER_REMOVED: &str = "member.removed";
    pub const VERIFICATION_DOCUMENT_UPLOADED: &str = "verification.document_uploaded";
    pub const VERIFICATION_DOCUMENT_REMOVED: &str = "verification.document_removed";
    pub const VERIFICATION_DOCUMENT_VIEWED: &str = "verification.document_viewed";
    pub const VERIFICATION_SUBMITTED: &str = "verification.submitted";
    pub const VERIFICATION_APPROVED: &str = "verification.approved";
    pub const VERIFICATION_REJECTED: &str = "verification.rejected";
    pub const ORGANIZATION_SUSPENDED: &str = "organization.suspended";
    pub const ORGANIZATION_REACTIVATED: &str = "organization.reactivated";
    pub const USER_SUSPENDED: &str = "user.suspended";
    pub const USER_RESTORED: &str = "user.restored";
    pub const USER_SESSIONS_REVOKED: &str = "user.sessions_revoked";
    pub const PROJECT_LIVE_ENABLED: &str = "project.live_enabled";
    pub const PROJECT_LIVE_DISABLED: &str = "project.live_disabled";
    pub const PLATFORM_ROLE_GRANTED: &str = "platform.role_granted";
    pub const STAFF_INVITED: &str = "staff.invited";
    pub const STAFF_INVITATION_RESENT: &str = "staff.invitation_resent";
    pub const STAFF_INVITATION_REVOKED: &str = "staff.invitation_revoked";
    pub const STAFF_JOINED: &str = "staff.joined";
    pub const STAFF_ALERT_PHONE_CHANGED: &str = "platform.alert_phone_changed";
    pub const PLATFORM_ROLE_REVOKED: &str = "platform.role_revoked";
    pub const SYSTEM_EVENT_RETRIED: &str = "system.event_retried";
    pub const ORGANIZATION_UPDATED: &str = "organization.updated";
    pub const ORGANIZATION_MFA_REQUIRED: &str = "organization.mfa_required";
    pub const ORGANIZATION_MFA_NOT_REQUIRED: &str = "organization.mfa_not_required";
    pub const BRANCH_CREATED: &str = "branch.created";
    pub const BRANCH_UPDATED: &str = "branch.updated";
    pub const BRANCH_ARCHIVED: &str = "branch.archived";
    pub const BRANCH_RESTORED: &str = "branch.restored";
    pub const PROJECT_UPDATED: &str = "project.updated";
    pub const PROJECT_ARCHIVED: &str = "project.archived";
    pub const PROJECT_RESTORED: &str = "project.restored";
    pub const INVOICE_CREATED: &str = "invoice.created";
    pub const INVOICE_VOIDED: &str = "invoice.voided";
    pub const INVOICE_REMINDER_SENT: &str = "invoice.reminder_sent";
    pub const REFUND_REQUESTED: &str = "refund.requested";
    pub const REFUND_APPROVED: &str = "refund.approved";
    pub const REFUND_REJECTED: &str = "refund.rejected";
    pub const REFUND_SUCCEEDED: &str = "refund.succeeded";
    pub const REFUND_FAILED: &str = "refund.failed";
    pub const REFUND_REVIEW: &str = "refund.review";
    pub const INVOICE_LATE_PAYMENT_KEPT: &str = "invoice.late_payment_kept";
    pub const INVOICE_LATE_PAYMENT_REFUND_REQUESTED: &str = "invoice.late_payment_refund_requested";
    pub const INVOICE_LATE_PAYMENT_REFUNDED: &str = "invoice.late_payment_refunded";
    pub const INVOICE_LATE_PAYMENT_REFUND_FAILED: &str = "invoice.late_payment_refund_failed";
    pub const INVOICE_LATE_PAYMENT_REFUND_REVIEW: &str = "invoice.late_payment_refund_review";
    pub const CREDIT_BUNDLE_PURCHASED: &str = "credit_bundle.purchase_started";
    pub const CREDIT_BUNDLE_CREATED: &str = "credit_bundle.created";
    pub const CREDIT_BUNDLE_UPDATED: &str = "credit_bundle.updated";
    pub const PROJECT_CREDITS_ALLOCATED: &str = "project_credits.allocated";
    pub const PROJECT_CREDITS_RETURNED: &str = "project_credits.returned";
    pub const PROJECT_CREDITS_CLOSED: &str = "project_credits.closed";
    pub const MESSAGE_SENT: &str = "message.queued";
    pub const NOTIFICATION_SETTINGS_UPDATED: &str = "notification_settings.updated";
    pub const MESSAGE_TEMPLATE_CREATED: &str = "message_template.created";
    pub const MESSAGE_TEMPLATE_UPDATED: &str = "message_template.updated";
    pub const MESSAGE_TEMPLATE_DELETED: &str = "message_template.deleted";
    pub const PAYMENT_REQUESTED: &str = "payment.requested";
    pub const RISK_FLAG_REVIEWED: &str = "risk_flag.reviewed";
    pub const CASE_OPENED: &str = "case.opened";
    pub const CASE_UPDATED: &str = "case.updated";
    pub const CASE_RESOLVED: &str = "case.resolved";
    pub const CASE_REOPENED: &str = "case.reopened";
    pub const WORK_ASSIGNED: &str = "work.assigned";
    pub const WORK_UNASSIGNED: &str = "work.unassigned";
    pub const STAFF_NOTE_ADDED: &str = "work.note_added";
    pub const BILLING_PLAN_CHOSEN: &str = "billing.plan_chosen";
    pub const BILLING_PLAN_CANCELLED: &str = "billing.plan_cancelled";
    pub const BILLING_PAYMENT_STARTED: &str = "billing.payment_started";
    pub const BILLING_INVOICE_VOIDED: &str = "billing.invoice_voided";
    pub const BILLING_HOLD_PLACED: &str = "billing.hold_placed";
    pub const BILLING_HOLD_LIFTED: &str = "billing.hold_lifted";
    pub const PLAN_OVERRIDES_SET: &str = "plan.overrides_set";
    pub const PLAN_OVERRIDES_CLEARED: &str = "plan.overrides_cleared";
    pub const PLAN_ADDON_SET: &str = "plan.addon_set";
    pub const SETTLEMENT_HOLD_SET: &str = "settlement.hold_set";
    pub const SETTLEMENT_HOLD_CLEARED: &str = "settlement.hold_cleared";
    pub const PAYOUT_ACCOUNT_SET: &str = "payout_account.set";
    pub const PAYOUT_ACCOUNT_CHANGE_CANCELLED: &str = "payout_account.change_cancelled";
    pub const PAYOUT_ACCOUNT_ACTIVATED: &str = "payout_account.activated";
    pub const PAYOUT_REQUESTED: &str = "payout.requested";
    pub const PAYOUT_SCHEDULED: &str = "payout.scheduled";
    pub const PAYOUT_SUCCEEDED: &str = "payout.succeeded";
    pub const PAYOUT_FAILED: &str = "payout.failed";
    pub const PAYOUT_NEEDS_REVIEW: &str = "payout.needs_review";
    pub const PAYOUTS_PAUSED: &str = "payouts.paused";
    pub const PAYOUTS_RESUMED: &str = "payouts.resumed";
    pub const RECONCILIATION_MISMATCH: &str = "reconciliation.mismatch";
    pub const RECONCILIATION_RUN: &str = "reconciliation.run";
    pub const PAYOUTS_ENVIRONMENT_RESUMED: &str = "payouts.environment_resumed";
    pub const PAYMENT_RECHECK_REQUESTED: &str = "payment.recheck_requested";
    pub const WEBHOOK_REDELIVERY_REQUESTED: &str = "webhook_delivery.redelivery_requested";
    pub const PAYMENT_LINK_CREATED: &str = "payment_link.created";
    pub const PAYMENT_LINK_ENABLED: &str = "payment_link.enabled";
    pub const PAYMENT_LINK_DISABLED: &str = "payment_link.disabled";
    pub const WEBHOOK_ENDPOINT_CREATED: &str = "webhook_endpoint.created";
    pub const WEBHOOK_ENDPOINT_ENABLED: &str = "webhook_endpoint.enabled";
    pub const WEBHOOK_ENDPOINT_DISABLED: &str = "webhook_endpoint.disabled";
    pub const WEBHOOK_ENDPOINT_SECRET_ROTATED: &str = "webhook_endpoint.secret_rotated";
    pub const PROVIDER_CREDENTIALS_SAVED: &str = "provider_credentials.saved";
    pub const PROVIDER_CREDENTIALS_REMOVED: &str = "provider_credentials.removed";
}

#[derive(Debug, Clone)]
pub struct AuditEvent {
    pub actor_type: ActorType,
    pub actor_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub action: &'static str,
    pub target_type: Option<&'static str>,
    pub target_id: Option<Uuid>,
    pub context: RequestContext,
    pub metadata: Value,
}

impl AuditEvent {
    pub fn by_user(user_id: Uuid, action: &'static str) -> Self {
        Self::new(ActorType::User, Some(user_id), action)
    }

    pub fn by_api_credential(credential_id: Uuid, action: &'static str) -> Self {
        Self::new(ActorType::ApiCredential, Some(credential_id), action)
    }

    pub fn by_system(action: &'static str) -> Self {
        Self::new(ActorType::System, None, action)
    }

    fn new(actor_type: ActorType, actor_id: Option<Uuid>, action: &'static str) -> Self {
        Self {
            actor_type,
            actor_id,
            organization_id: None,
            action,
            target_type: None,
            target_id: None,
            context: RequestContext::default(),
            metadata: Value::Object(Default::default()),
        }
    }

    pub fn organization(mut self, id: Uuid) -> Self {
        self.organization_id = Some(id);
        self
    }

    pub fn target(mut self, target_type: &'static str, id: Uuid) -> Self {
        self.target_type = Some(target_type);
        self.target_id = Some(id);
        self
    }

    pub fn context(mut self, ctx: &RequestContext) -> Self {
        self.context = ctx.clone();
        self
    }

    /// Attaches non-sensitive metadata. Must be a JSON object.
    pub fn metadata(mut self, metadata: Value) -> Self {
        if metadata.is_object() {
            self.metadata = metadata;
        }
        self
    }
}

/// Writes an audit entry using any executor (pool or open transaction).
pub async fn record<'e, E>(executor: E, event: &AuditEvent) -> Result<Uuid>
where
    E: sqlx::PgExecutor<'e>,
{
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO audit_logs
            (id, actor_type, actor_id, organization_id, action, target_type, target_id,
             request_id, ip_address, user_agent, metadata)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::inet, $10, $11)",
    )
    .bind(id)
    .bind(event.actor_type)
    .bind(event.actor_id)
    .bind(event.organization_id)
    .bind(event.action)
    .bind(event.target_type)
    .bind(event.target_id)
    .bind(event.context.request_id.as_deref())
    .bind(event.context.ip_address.as_deref())
    .bind(
        event
            .context
            .user_agent
            .as_deref()
            .map(|ua| truncate(ua, 512)),
    )
    .bind(&event.metadata)
    .execute(executor)
    .await?;
    Ok(id)
}

/// An audit entry as exposed through the API.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AuditLogEntry {
    pub id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub actor_type: ActorType,
    pub actor_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub request_id: Option<String>,
    pub metadata: Value,
}

const ENTRY_COLUMNS: &str = "id, occurred_at, actor_type, actor_id, organization_id, action, \
                             target_type, target_id, request_id, metadata";

/// Most recent entries for one organization. Callers must authorise first.
pub async fn list_for_organization(
    pool: &sqlx::PgPool,
    organization_id: Uuid,
    limit: i64,
) -> Result<Vec<AuditLogEntry>> {
    let sql = format!(
        "SELECT {ENTRY_COLUMNS} FROM audit_logs WHERE organization_id = $1
         ORDER BY occurred_at DESC LIMIT $2"
    );
    Ok(sqlx::query_as(&sql)
        .bind(organization_id)
        .bind(limit.clamp(1, 200))
        .fetch_all(pool)
        .await?)
}

fn truncate(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

/// Filters for the platform-wide audit search. All optional; results are newest
/// first and paged with `before` (the `occurred_at` of the last entry seen).
#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct AuditSearch {
    /// Matches actions that start with this text, e.g. `verification.` or `user.login`.
    pub action: Option<String>,
    pub organization_id: Option<Uuid>,
    pub actor_id: Option<Uuid>,
    pub target_id: Option<Uuid>,
    pub before: Option<DateTime<Utc>>,
    /// 1–100, default 50.
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AuditSearchEntry {
    pub id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub actor_type: ActorType,
    pub actor_id: Option<Uuid>,
    pub actor_name: Option<String>,
    pub actor_email: Option<String>,
    pub organization_id: Option<Uuid>,
    pub organization_name: Option<String>,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub request_id: Option<String>,
    pub ip_address: Option<String>,
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AuditPage {
    pub entries: Vec<AuditSearchEntry>,
    /// Pass as `before` to load older entries; null when there are no more.
    pub next_before: Option<DateTime<Utc>>,
}

/// Platform-wide search. Callers must hold `platform.audit.read`.
pub async fn search(pool: &sqlx::PgPool, filter: &AuditSearch) -> Result<AuditPage> {
    let limit = filter.limit.unwrap_or(50).clamp(1, 100);
    let action = filter
        .action
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(|a| {
            a.chars()
                .filter(|c| c.is_ascii_lowercase() || *c == '_' || *c == '.')
                .collect::<String>()
        });
    let entries = sqlx::query_as::<_, AuditSearchEntry>(
        "SELECT a.id, a.occurred_at, a.actor_type, a.actor_id, u.full_name AS actor_name, u.email AS actor_email,
                a.organization_id, o.name AS organization_name, a.action, a.target_type, a.target_id,
                a.request_id, regexp_replace(host(a.ip_address), '^::ffff:', '') AS ip_address, a.metadata
           FROM audit_logs a
      LEFT JOIN users u ON a.actor_type = 'user' AND u.id = a.actor_id
      LEFT JOIN organizations o ON o.id = a.organization_id
          WHERE ($1::text IS NULL OR a.action LIKE $1 || '%')
            AND ($2::uuid IS NULL OR a.organization_id = $2)
            AND ($3::uuid IS NULL OR a.actor_id = $3)
            AND ($4::uuid IS NULL OR a.target_id = $4)
            AND ($5::timestamptz IS NULL OR a.occurred_at < $5)
          ORDER BY a.occurred_at DESC
          LIMIT $6",
    )
    .bind(action)
    .bind(filter.organization_id)
    .bind(filter.actor_id)
    .bind(filter.target_id)
    .bind(filter.before)
    .bind(limit + 1)
    .fetch_all(pool)
    .await?;
    let has_more = entries.len() as i64 > limit;
    let entries: Vec<_> = entries.into_iter().take(limit as usize).collect();
    let next_before = if has_more {
        entries.last().map(|e| e.occurred_at)
    } else {
        None
    };
    Ok(AuditPage {
        entries,
        next_before,
    })
}
