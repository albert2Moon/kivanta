//! Data exports: a ZIP of a person's own data, or of an organisation's data
//! (owners only).
//!
//! Requesting one stores a pending row and queues the build; the worker builds
//! the ZIP (CSV for payment records, JSON for the rest), stores it, and emails
//! the requester. It can be downloaded by the requester for 7 days, then the
//! file is deleted. One export per person and scope is built at a time.
//! Payer numbers are masked, as in the other CSV downloads.

use std::io::Write;

use chrono::{DateTime, Duration, Utc};
use kivanta_access::{MembershipAccess, roles};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use kivanta_outbox::{NewEvent, topics};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

/// How long a finished export can be downloaded.
pub const KEEP_DAYS: i64 = 7;

text_enum! {
    pub enum ExportScope {
        Personal => "personal",
        Organization => "organization",
    }
}

text_enum! {
    pub enum ExportStatus {
        Pending => "pending",
        Ready => "ready",
        Failed => "failed",
        Expired => "expired",
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DataExport {
    pub id: Uuid,
    pub scope: ExportScope,
    pub organization_id: Option<Uuid>,
    pub status: ExportStatus,
    pub size_bytes: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub ready_at: Option<DateTime<Utc>>,
    /// When the file is deleted.
    pub expires_at: Option<DateTime<Utc>>,
}

const COLUMNS: &str =
    "id, scope, organization_id, status, size_bytes, created_at, ready_at, expires_at";

fn require_owner(access: &MembershipAccess) -> Result<()> {
    if access.role == roles::ORG_OWNER {
        Ok(())
    } else {
        Err(Error::Forbidden)
    }
}

async fn request(
    pool: &PgPool,
    user_id: Uuid,
    organization_id: Option<Uuid>,
    ctx: &RequestContext,
) -> Result<DataExport> {
    let scope = if organization_id.is_some() {
        ExportScope::Organization
    } else {
        ExportScope::Personal
    };
    let mut tx = pool.begin().await?;
    let export: Option<DataExport> = sqlx::query_as(&format!(
        "INSERT INTO data_exports (id, scope, requested_by, organization_id)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT DO NOTHING
         RETURNING {COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(scope)
    .bind(user_id)
    .bind(organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let export = export.ok_or_else(|| {
        Error::Conflict(
            "an export is already being prepared; you'll get an email when it's ready".into(),
        )
    })?;
    let event = match organization_id {
        Some(org) => AuditEvent::by_user(user_id, actions::ORGANIZATION_EXPORT_REQUESTED)
            .organization(org)
            .target("organization", org),
        None => {
            AuditEvent::by_user(user_id, actions::USER_EXPORT_REQUESTED).target("user", user_id)
        }
    };
    kivanta_audit::record(&mut *tx, &event.context(ctx)).await?;
    kivanta_outbox::enqueue(
        &mut *tx,
        NewEvent {
            topic: topics::EXPORT_REQUESTED,
            aggregate_type: "data_export",
            aggregate_id: export.id,
            organization_id,
            payload: json!({ "export_id": export.id }),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(export)
}

async fn list(
    pool: &PgPool,
    user_id: Option<Uuid>,
    organization_id: Option<Uuid>,
) -> Result<Vec<DataExport>> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM data_exports
          WHERE ($1::uuid IS NULL OR (requested_by = $1 AND scope = 'personal'))
            AND ($2::uuid IS NULL OR organization_id = $2)
          ORDER BY created_at DESC LIMIT 10"
    ))
    .bind(user_id)
    .bind(organization_id)
    .fetch_all(pool)
    .await?)
}

pub async fn request_personal(
    pool: &PgPool,
    user_id: Uuid,
    ctx: &RequestContext,
) -> Result<DataExport> {
    request(pool, user_id, None, ctx).await
}

pub async fn list_personal(pool: &PgPool, user_id: Uuid) -> Result<Vec<DataExport>> {
    list(pool, Some(user_id), None).await
}

pub async fn request_organization(
    pool: &PgPool,
    access: &MembershipAccess,
    ctx: &RequestContext,
) -> Result<DataExport> {
    require_owner(access)?;
    request(pool, access.user_id, Some(access.organization_id), ctx).await
}

pub async fn list_organization(
    pool: &PgPool,
    access: &MembershipAccess,
) -> Result<Vec<DataExport>> {
    require_owner(access)?;
    list(pool, None, Some(access.organization_id)).await
}

/// A ready file and its download name.
pub struct ExportFile {
    pub filename: String,
    pub bytes: Vec<u8>,
}

async fn download(
    pool: &PgPool,
    user_id: Uuid,
    export_id: Uuid,
    organization_id: Option<Uuid>,
    ctx: &RequestContext,
) -> Result<ExportFile> {
    let row: Option<(Vec<u8>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT file, created_at FROM data_exports
          WHERE id = $1 AND status = 'ready' AND expires_at > now()
            AND CASE WHEN $3::uuid IS NULL THEN requested_by = $2 AND scope = 'personal'
                     ELSE organization_id = $3 END",
    )
    .bind(export_id)
    .bind(user_id)
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    let (bytes, created_at) = row.ok_or(Error::NotFound("export"))?;
    let event = match organization_id {
        Some(org) => AuditEvent::by_user(user_id, actions::ORGANIZATION_EXPORT_DOWNLOADED)
            .organization(org)
            .target("data_export", export_id),
        None => AuditEvent::by_user(user_id, actions::USER_EXPORT_DOWNLOADED)
            .target("data_export", export_id),
    };
    kivanta_audit::record(pool, &event.context(ctx)).await?;
    let what = if organization_id.is_some() {
        "organisation"
    } else {
        "personal"
    };
    Ok(ExportFile {
        filename: format!("kivanta-{what}-data-{}.zip", created_at.format("%Y-%m-%d")),
        bytes,
    })
}

pub async fn download_personal(
    pool: &PgPool,
    user_id: Uuid,
    export_id: Uuid,
    ctx: &RequestContext,
) -> Result<ExportFile> {
    download(pool, user_id, export_id, None, ctx).await
}

pub async fn download_organization(
    pool: &PgPool,
    access: &MembershipAccess,
    export_id: Uuid,
    ctx: &RequestContext,
) -> Result<ExportFile> {
    require_owner(access)?;
    download(
        pool,
        access.user_id,
        export_id,
        Some(access.organization_id),
        ctx,
    )
    .await
}

// ---- Building (worker) ----------------------------------------------------------------

/// Quotes a CSV cell and defuses spreadsheet formulas (`=`, `+`, `-`, `@`).
fn cell(value: &str) -> String {
    let defused = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    format!("\"{}\"", defused.replace('"', "\"\""))
}

/// Runs `sql` (one `text[]` column, bound to `$1`) and renders it as CSV.
async fn csv(pool: &PgPool, header: &[&str], sql: &str, id: Uuid) -> Result<String> {
    let rows: Vec<Vec<Option<String>>> = sqlx::query_scalar(sql).bind(id).fetch_all(pool).await?;
    let mut out = header.join(",");
    out.push_str("\r\n");
    for row in rows {
        let cells: Vec<String> = row
            .iter()
            .map(|c| cell(c.as_deref().unwrap_or("")))
            .collect();
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    Ok(out)
}

/// Runs `sql` (one `json` column, bound to `$1`) and returns the rows.
async fn json_rows(pool: &PgPool, sql: &str, id: Uuid) -> Result<Value> {
    let rows: Vec<Value> = sqlx::query_scalar(sql).bind(id).fetch_all(pool).await?;
    Ok(Value::Array(rows))
}

const MASKED: &str = "'256*******' || right";

async fn personal_files(pool: &PgPool, user_id: Uuid) -> Result<Vec<(String, Vec<u8>)>> {
    let profile = json_rows(
        pool,
        "SELECT json_build_object('id', id, 'email', email, 'full_name', full_name, 'phone', phone,
                'email_verified_at', email_verified_at, 'two_factor_on', totp_enabled_at IS NOT NULL,
                'last_login_at', last_login_at, 'created_at', created_at)
           FROM users WHERE id = $1",
        user_id,
    )
    .await?;
    let memberships = json_rows(
        pool,
        "SELECT json_build_object('organization', o.name, 'organization_id', o.id, 'kind', o.kind,
                'role', r.name, 'status', m.status, 'joined_at', m.created_at)
           FROM organization_members m JOIN organizations o ON o.id = m.organization_id
           JOIN roles r ON r.id = m.role_id
          WHERE m.user_id = $1 ORDER BY m.created_at",
        user_id,
    )
    .await?;
    let preferences = json_rows(
        pool,
        "SELECT json_build_object('category', category, 'email', email, 'updated_at', updated_at)
           FROM user_notification_preferences WHERE user_id = $1 ORDER BY category",
        user_id,
    )
    .await?;
    let sessions = csv(
        pool,
        &["signed_in_at", "last_seen_at", "ended_at", "ip_address", "device"],
        "SELECT ARRAY[created_at::text, last_seen_at::text, revoked_at::text, ip_address::text, user_agent]
           FROM sessions WHERE user_id = $1 ORDER BY created_at",
        user_id,
    )
    .await?;
    let activity = csv(
        pool,
        &["occurred_at", "action", "organization_id", "target_type", "target_id", "ip_address", "device"],
        "SELECT ARRAY[occurred_at::text, action, organization_id::text, target_type, target_id::text,
                      ip_address::text, user_agent]
           FROM audit_logs WHERE actor_type = 'user' AND actor_id = $1 ORDER BY occurred_at",
        user_id,
    )
    .await?;
    let profile = json!({
        "profile": profile.get(0).cloned().unwrap_or(Value::Null),
        "memberships": memberships,
        "email_preferences": preferences,
    });
    Ok(vec![
        (
            "account.json".into(),
            serde_json::to_vec_pretty(&profile).map_err(Error::internal)?,
        ),
        ("sessions.csv".into(), sessions.into_bytes()),
        ("activity.csv".into(), activity.into_bytes()),
    ])
}

async fn organization_files(pool: &PgPool, org: Uuid) -> Result<Vec<(String, Vec<u8>)>> {
    let organization = json_rows(
        pool,
        "SELECT to_json(o) FROM (
            SELECT id, name, kind, status, verification_status, created_at FROM organizations
             WHERE id = $1) o",
        org,
    )
    .await?;
    let members = json_rows(
        pool,
        "SELECT json_build_object('name', u.full_name, 'email', u.email, 'role', r.name,
                'status', m.status, 'joined_at', m.created_at)
           FROM organization_members m JOIN users u ON u.id = m.user_id
           JOIN roles r ON r.id = m.role_id
          WHERE m.organization_id = $1 ORDER BY m.created_at",
        org,
    )
    .await?;
    let projects = json_rows(
        pool,
        "SELECT json_build_object('id', p.id, 'name', p.name, 'status', p.status,
                'live_enabled_at', p.live_enabled_at, 'created_at', p.created_at,
                'api_keys', (SELECT coalesce(json_agg(json_build_object('name', k.name,
                    'environment', k.environment, 'key_prefix', k.key_prefix,
                    'created_at', k.created_at, 'revoked_at', k.revoked_at) ORDER BY k.created_at), '[]')
                    FROM api_credentials k WHERE k.project_id = p.id))
           FROM projects p WHERE p.organization_id = $1 ORDER BY p.created_at",
        org,
    )
    .await?;
    let payments = csv(
        pool,
        &["created_at", "payment_id", "environment", "project", "description", "payer", "amount_ugx",
          "status", "via", "network", "provider_reference", "failure_reason", "completed_at"],
        &format!(
            "SELECT ARRAY[p.created_at::text, p.id::text, p.environment, pr.name, p.description,
                    {MASKED}(p.payer_msisdn, 3), p.amount_minor::text, p.status, p.source, p.provider,
                    p.provider_reference, p.failure_reason, p.completed_at::text]
               FROM payments p LEFT JOIN projects pr ON pr.id = p.project_id
              WHERE p.organization_id = $1 ORDER BY p.created_at"
        ),
        org,
    )
    .await?;
    let refunds = csv(
        pool,
        &[
            "created_at",
            "refund_id",
            "payment_id",
            "environment",
            "to",
            "amount_ugx",
            "status",
            "reason",
            "provider_reference",
            "failure_reason",
            "completed_at",
        ],
        &format!(
            "SELECT ARRAY[created_at::text, id::text, payment_id::text, environment,
                    {MASKED}(msisdn, 3), amount_minor::text, status, reason, provider_reference,
                    failure_reason, completed_at::text]
               FROM refunds WHERE organization_id = $1 ORDER BY created_at"
        ),
        org,
    )
    .await?;
    let payouts = csv(
        pool,
        &["created_at", "payout_id", "environment", "project", "to", "account_name", "amount_ugx",
          "network_fee_ugx", "sent_ugx", "status", "provider_reference", "failure_reason", "completed_at"],
        &format!(
            "SELECT ARRAY[p.created_at::text, p.id::text, p.environment, pr.name, {MASKED}(p.msisdn, 3),
                    p.account_name, p.amount_minor::text, p.mtn_fee_minor::text, p.sent_minor::text,
                    p.status, p.provider_reference, p.failure_reason, p.completed_at::text]
               FROM payouts p LEFT JOIN projects pr ON pr.id = p.project_id
              WHERE p.organization_id = $1 ORDER BY p.created_at"
        ),
        org,
    )
    .await?;
    let invoices = csv(
        pool,
        &["created_at", "number", "customer_name", "customer_phone", "customer_email", "total_ugx",
          "due_date", "status", "paid_at", "voided_at"],
        "SELECT ARRAY[created_at::text, number::text, customer_name, customer_phone, customer_email,
                total_minor::text, due_date::text, status, paid_at::text, voided_at::text]
           FROM invoices WHERE organization_id = $1 ORDER BY created_at",
        org,
    )
    .await?;
    let audit = csv(
        pool,
        &[
            "occurred_at",
            "action",
            "actor_type",
            "actor_id",
            "target_type",
            "target_id",
            "ip_address",
        ],
        "SELECT ARRAY[occurred_at::text, action, actor_type, actor_id::text, target_type,
                target_id::text, ip_address::text]
           FROM audit_logs WHERE organization_id = $1 ORDER BY occurred_at",
        org,
    )
    .await?;
    let summary = json!({
        "organization": organization.get(0).cloned().unwrap_or(Value::Null),
        "members": members,
        "projects": projects,
    });
    Ok(vec![
        (
            "organization.json".into(),
            serde_json::to_vec_pretty(&summary).map_err(Error::internal)?,
        ),
        ("payments.csv".into(), payments.into_bytes()),
        ("refunds.csv".into(), refunds.into_bytes()),
        ("payouts.csv".into(), payouts.into_bytes()),
        ("invoices.csv".into(), invoices.into_bytes()),
        ("audit-log.csv".into(), audit.into_bytes()),
    ])
}

const README: &str = "Your Kivanta data export.\r\n\r\n\
JSON files hold account and organisation details; CSV files open in any spreadsheet.\r\n\
Amounts are whole Uganda shillings (UGX). Times are UTC. Phone numbers of payers are masked.\r\n";

fn zip(files: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in
        std::iter::once(("README.txt".to_owned(), README.as_bytes().to_vec())).chain(files)
    {
        writer.start_file(name, options).map_err(Error::internal)?;
        writer.write_all(&bytes).map_err(Error::internal)?;
    }
    Ok(writer.finish().map_err(Error::internal)?.into_inner())
}

/// Who to email once an export is ready.
pub struct ReadyEmail {
    pub email: String,
    pub full_name: String,
    pub scope: ExportScope,
    pub organization_name: Option<String>,
    pub organization_kind: Option<String>,
    pub expires_at: DateTime<Utc>,
}

/// Worker: builds a pending export. `None` when there is nothing to send
/// (already built, or the requester has gone).
pub async fn build(pool: &PgPool, export_id: Uuid) -> Result<Option<ReadyEmail>> {
    let row: Option<(ExportScope, Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT scope, requested_by, organization_id FROM data_exports
          WHERE id = $1 AND status = 'pending'",
    )
    .bind(export_id)
    .fetch_optional(pool)
    .await?;
    let Some((scope, user_id, organization_id)) = row else {
        return Ok(None);
    };
    let files = match organization_id {
        Some(org) => organization_files(pool, org).await,
        None => personal_files(pool, user_id).await,
    };
    let bytes = match files.and_then(zip) {
        Ok(bytes) => bytes,
        Err(err) => {
            sqlx::query("UPDATE data_exports SET status = 'failed', failure = $2 WHERE id = $1")
                .bind(export_id)
                .bind(err.to_string())
                .execute(pool)
                .await?;
            return Err(err);
        }
    };
    let expires_at = Utc::now() + Duration::days(KEEP_DAYS);
    sqlx::query(
        "UPDATE data_exports SET status = 'ready', file = $2, size_bytes = $3,
                ready_at = now(), expires_at = $4
          WHERE id = $1 AND status = 'pending'",
    )
    .bind(export_id)
    .bind(&bytes)
    .bind(i64::try_from(bytes.len()).unwrap_or(i64::MAX))
    .bind(expires_at)
    .execute(pool)
    .await?;
    let who: Option<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT u.email, u.full_name, o.name, o.kind FROM users u
           LEFT JOIN organizations o ON o.id = $2
          WHERE u.id = $1 AND u.status = 'active'",
    )
    .bind(user_id)
    .bind(organization_id)
    .fetch_optional(pool)
    .await?;
    Ok(who.map(
        |(email, full_name, organization_name, organization_kind)| ReadyEmail {
            email,
            full_name,
            scope,
            organization_name,
            organization_kind,
            expires_at,
        },
    ))
}

/// Worker job: deletes files past their 7 days.
pub async fn expire_due(pool: &PgPool) -> Result<u64> {
    Ok(sqlx::query(
        "UPDATE data_exports SET status = 'expired', file = NULL
          WHERE status = 'ready' AND expires_at <= now()",
    )
    .execute(pool)
    .await?
    .rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zips_hold_a_readme_and_the_files() {
        let bytes = zip(vec![("a.csv".into(), b"x,y\r\n".to_vec())]).expect("zip");
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("archive");
        assert_eq!(archive.len(), 2);
        assert!(archive.by_name("README.txt").is_ok());
        assert!(archive.by_name("a.csv").is_ok());
        assert_eq!(cell("=1+1"), "\"'=1+1\"");
    }
}
