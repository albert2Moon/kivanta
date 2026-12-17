//! Audit logging.
//!
//! Security-relevant actions are recorded in `audit_logs`, which the database makes
//! append-only. Record audit entries inside the same transaction as the change they
//! describe so that the log can never disagree with the data.
//!
//! Metadata must never contain secrets, tokens, passwords or full payment details.

use chrono::{DateTime, Utc};
use kivanta_core::{RequestContext, Result, text_enum};
use serde::Serialize;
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
    pub const USER_EMAIL_VERIFIED: &str = "user.email_verified";
    pub const USER_PASSWORD_RESET_REQUESTED: &str = "user.password_reset_requested";
    pub const USER_PASSWORD_RESET: &str = "user.password_reset";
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
