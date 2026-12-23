//! Control casework: a case log for customer complaints and disputes, and one
//! shared way to assign queue items to a staff member and keep internal notes
//! on them.
//!
//! Work items are cases, verification reviews, risk flags, and payouts and
//! refunds under review. Assigning or noting never decides anything: approving
//! a verification, reviewing a flag or settling a payout stays with the existing
//! actions. Notes are staff-only and append-only (a database trigger refuses
//! edits). Cases never move money; a refund is still the business's decision,
//! made from its own dashboard.

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result, text_enum,
    validation::{Validator, is_valid_email, normalize_email},
};
use kivanta_outbox::{NewEvent, topics};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

text_enum! {
    /// What a case is about.
    pub enum CaseCategory {
        PaymentNotReceived => "payment_not_received",
        WrongAmount => "wrong_amount",
        RefundRequest => "refund_request",
        FraudReport => "fraud_report",
        PayoutProblem => "payout_problem",
        AccountAccess => "account_access",
        Other => "other",
    }
}

text_enum! {
    /// How the complaint reached Kivanta.
    pub enum CaseChannel {
        Phone => "phone",
        Email => "email",
        Sms => "sms",
        Whatsapp => "whatsapp",
        InPerson => "in_person",
        Other => "other",
    }
}

text_enum! {
    pub enum CasePriority {
        Low => "low",
        Normal => "normal",
        High => "high",
        Urgent => "urgent",
    }
}

text_enum! {
    pub enum CaseStatus {
        Open => "open",
        WaitingOnBusiness => "waiting_on_business",
        WaitingOnCustomer => "waiting_on_customer",
        Resolved => "resolved",
    }
}

text_enum! {
    /// Kinds of Control item that can be assigned and noted.
    pub enum WorkTarget {
        Case => "case",
        Verification => "verification",
        RiskFlag => "risk_flag",
        Payout => "payout",
        Refund => "refund",
    }
}

/// `CASE-000123`.
pub fn case_reference(number: i64) -> String {
    format!("CASE-{number:06}")
}

/* ------------------------------------------------------------------ cases */

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct NewCase {
    pub category: CaseCategory,
    pub channel: CaseChannel,
    /// Default `normal`.
    pub priority: Option<CasePriority>,
    /// 3–120 characters.
    pub subject: String,
    /// What the person said; 3–4000 characters.
    pub description: String,
    /// Who complained (a payer, a business owner, anyone); 1–120 characters.
    pub contact_name: String,
    pub contact_phone: Option<String>,
    pub contact_email: Option<String>,
    pub organization_id: Option<Uuid>,
    /// Kivanta payment id or the network's transaction id. When it matches a
    /// payment, the case is linked to it and to its organisation.
    pub payment_reference: Option<String>,
    /// Default true: the person logging the case works it.
    pub assign_to_me: Option<bool>,
}

fn clean(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

/// Opens a case. Returns its id.
pub async fn open_case(
    pool: &PgPool,
    staff_id: Uuid,
    input: NewCase,
    ctx: &RequestContext,
) -> Result<Uuid> {
    let subject = input.subject.trim().to_owned();
    let description = input.description.trim().to_owned();
    let contact_name = input.contact_name.trim().to_owned();
    let contact_phone = clean(input.contact_phone.as_deref());
    let contact_email = clean(input.contact_email.as_deref()).map(|e| normalize_email(&e));
    let reference = clean(input.payment_reference.as_deref());
    let mut v = Validator::new();
    v.length("subject", &subject, 3, 120)
        .length("description", &description, 3, 4000)
        .length("contact_name", &contact_name, 1, 120)
        .check(
            contact_phone.as_deref().is_none_or(|p| {
                p.len() <= 20 && p.chars().all(|c| c.is_ascii_digit() || " +-()".contains(c))
            }),
            "contact_phone",
            "must be a phone number",
        )
        .check(
            contact_email.as_deref().is_none_or(is_valid_email),
            "contact_email",
            "must be an email address",
        )
        .check(
            reference.as_deref().is_none_or(|r| r.len() <= 100),
            "payment_reference",
            "must be at most 100 characters",
        );
    v.finish()?;

    let mut organization_id = input.organization_id;
    if let Some(org) = organization_id {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM organizations WHERE id = $1)")
                .bind(org)
                .fetch_one(pool)
                .await?;
        if !exists {
            return Err(Error::validation("organization_id", "no such organisation"));
        }
    }
    let mut payment_id = None;
    if let Some(r) = &reference {
        let found: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, organization_id FROM payments
              WHERE id::text = $1 OR provider_reference = $1
              ORDER BY created_at DESC LIMIT 1",
        )
        .bind(r.to_lowercase())
        .fetch_optional(pool)
        .await?;
        let Some((pid, porg)) = found else {
            return Err(Error::validation(
                "payment_reference",
                "no payment has this id or network transaction id",
            ));
        };
        if organization_id.is_some_and(|o| o != porg) {
            return Err(Error::validation(
                "payment_reference",
                "this payment belongs to a different organisation",
            ));
        }
        organization_id = Some(porg);
        payment_id = Some(pid);
    }

    let id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO support_cases (id, category, channel, priority, subject, description,
                contact_name, contact_phone, contact_email, organization_id, payment_id, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(input.category)
    .bind(input.channel)
    .bind(input.priority.unwrap_or(CasePriority::Normal))
    .bind(&subject)
    .bind(&description)
    .bind(&contact_name)
    .bind(&contact_phone)
    .bind(&contact_email)
    .bind(organization_id)
    .bind(payment_id)
    .bind(staff_id)
    .execute(&mut *tx)
    .await?;
    if input.assign_to_me.unwrap_or(true) {
        sqlx::query(
            "INSERT INTO staff_assignments (target_type, target_id, assigned_to, assigned_by)
             VALUES ('case', $1, $2, $2)",
        )
        .bind(id)
        .bind(staff_id)
        .execute(&mut *tx)
        .await?;
    }
    let mut event = AuditEvent::by_user(staff_id, actions::CASE_OPENED)
        .target("case", id)
        .context(ctx)
        .metadata(json!({ "category": input.category, "payment_id": payment_id }));
    if let Some(org) = organization_id {
        event = event.organization(org);
    }
    kivanta_audit::record(&mut *tx, &event).await?;
    tx.commit().await?;
    Ok(id)
}

text_enum! {
    /// Which cases to list.
    pub enum CaseView {
        /// Not resolved (the default).
        Active => "active",
        Resolved => "resolved",
        All => "all",
    }
}

text_enum! {
    pub enum AssigneeFilter {
        Me => "me",
        Unassigned => "unassigned",
        Anyone => "anyone",
    }
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
pub struct CaseFilter {
    /// `active` (default), `resolved` or `all`.
    pub view: Option<CaseView>,
    /// `anyone` (default), `me` or `unassigned`.
    pub assignee: Option<AssigneeFilter>,
    pub organization_id: Option<Uuid>,
    pub payment_id: Option<Uuid>,
    /// Matches the case number, subject, contact or organisation name.
    pub q: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CaseRow {
    pub id: Uuid,
    /// `CASE-000123`.
    pub reference: String,
    pub category: CaseCategory,
    pub channel: CaseChannel,
    pub priority: CasePriority,
    pub status: CaseStatus,
    pub subject: String,
    pub contact_name: String,
    pub organization_id: Option<Uuid>,
    pub organization_name: Option<String>,
    pub payment_id: Option<Uuid>,
    pub assigned_to: Option<Uuid>,
    pub assigned_to_name: Option<String>,
    pub note_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CaseList {
    /// Cases not yet resolved.
    pub active: i64,
    /// Active cases assigned to you.
    pub mine: i64,
    /// Active cases nobody is working.
    pub unassigned: i64,
    pub cases: Vec<CaseRow>,
}

const CASE_SELECT: &str = "
    SELECT c.id, 'CASE-' || lpad(c.number::text, 6, '0') AS reference, c.category, c.channel,
           c.priority, c.status, c.subject, c.contact_name, c.organization_id,
           o.name AS organization_name, c.payment_id, a.assigned_to, u.full_name AS assigned_to_name,
           (SELECT COUNT(*) FROM staff_notes n WHERE n.target_type = 'case' AND n.target_id = c.id) AS note_count,
           c.created_at, c.updated_at
      FROM support_cases c
 LEFT JOIN organizations o ON o.id = c.organization_id
 LEFT JOIN staff_assignments a ON a.target_type = 'case' AND a.target_id = c.id
 LEFT JOIN users u ON u.id = a.assigned_to";

pub async fn list_cases(pool: &PgPool, viewer: Uuid, filter: &CaseFilter) -> Result<CaseList> {
    let (active, mine, unassigned): (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*),
                COUNT(*) FILTER (WHERE a.assigned_to = $1),
                COUNT(*) FILTER (WHERE a.assigned_to IS NULL)
           FROM support_cases c
      LEFT JOIN staff_assignments a ON a.target_type = 'case' AND a.target_id = c.id
          WHERE c.status <> 'resolved'",
    )
    .bind(viewer)
    .fetch_one(pool)
    .await?;
    let q = clean(filter.q.as_deref()).map(|q| q.chars().take(100).collect::<String>());
    let cases = sqlx::query_as::<_, CaseRow>(&format!(
        "{CASE_SELECT}
          WHERE ($1 = 'all' OR ($1 = 'resolved') = (c.status = 'resolved'))
            AND ($2 = 'anyone' OR ($2 = 'me' AND a.assigned_to = $3) OR ($2 = 'unassigned' AND a.assigned_to IS NULL))
            AND ($4::uuid IS NULL OR c.organization_id = $4)
            AND ($5::uuid IS NULL OR c.payment_id = $5)
            AND ($6::text IS NULL
                 OR 'CASE-' || lpad(c.number::text, 6, '0') ILIKE '%' || $6 || '%'
                 OR c.subject ILIKE '%' || $6 || '%'
                 OR c.contact_name ILIKE '%' || $6 || '%'
                 OR c.contact_phone ILIKE '%' || $6 || '%'
                 OR o.name ILIKE '%' || $6 || '%')
          ORDER BY CASE c.priority WHEN 'urgent' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
                   c.created_at
          LIMIT 300"
    ))
    .bind(filter.view.unwrap_or(CaseView::Active))
    .bind(filter.assignee.unwrap_or(AssigneeFilter::Anyone))
    .bind(viewer)
    .bind(filter.organization_id)
    .bind(filter.payment_id)
    .bind(q)
    .fetch_all(pool)
    .await?;
    Ok(CaseList {
        active,
        mine,
        unassigned,
        cases,
    })
}

/// The payment a case is about, as staff see it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CasePayment {
    pub id: Uuid,
    pub amount_minor: i64,
    pub status: String,
    pub environment: Environment,
    pub description: String,
    /// Masked.
    pub payer: String,
    pub provider_reference: Option<String>,
    /// Null for business payments (dashboard, links, QR).
    pub project_name: Option<String>,
    /// Sum of refunds that succeeded.
    pub refunded_minor: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CaseDetail {
    #[serde(flatten)]
    pub case: CaseRow,
    pub description: String,
    pub contact_phone: Option<String>,
    pub contact_email: Option<String>,
    pub created_by_name: String,
    pub resolution: Option<String>,
    pub resolved_by_name: Option<String>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub payment: Option<CasePayment>,
    pub work: WorkItem,
}

pub async fn case_detail(pool: &PgPool, id: Uuid) -> Result<CaseDetail> {
    let case = sqlx::query_as::<_, CaseRow>(&format!("{CASE_SELECT} WHERE c.id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound("case"))?;
    #[allow(clippy::type_complexity)]
    let (
        description,
        contact_phone,
        contact_email,
        created_by_name,
        resolution,
        resolved_by_name,
        resolved_at,
    ): (
        String,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        Option<String>,
        Option<DateTime<Utc>>,
    ) = sqlx::query_as(
        "SELECT c.description, c.contact_phone, c.contact_email, cb.full_name, c.resolution,
                rb.full_name, c.resolved_at
           FROM support_cases c
           JOIN users cb ON cb.id = c.created_by
      LEFT JOIN users rb ON rb.id = c.resolved_by
          WHERE c.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    let payment = match case.payment_id {
        Some(pid) => sqlx::query_as::<_, CasePayment>(
            "SELECT p.id, p.amount_minor, p.status, p.environment, p.description,
                    '256*******' || right(p.payer_msisdn, 3) AS payer, p.provider_reference,
                    pr.name AS project_name,
                    COALESCE((SELECT SUM(r.amount_minor) FROM refunds r
                               WHERE r.payment_id = p.id AND r.status = 'succeeded'), 0)::bigint AS refunded_minor,
                    p.created_at
               FROM payments p LEFT JOIN projects pr ON pr.id = p.project_id
              WHERE p.id = $1",
        )
        .bind(pid)
        .fetch_optional(pool)
        .await?,
        None => None,
    };
    Ok(CaseDetail {
        work: work_item(pool, WorkTarget::Case, id).await?,
        case,
        description,
        contact_phone,
        contact_email,
        created_by_name,
        resolution,
        resolved_by_name,
        resolved_at,
        payment,
    })
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CaseUpdate {
    pub status: Option<CaseStatus>,
    pub priority: Option<CasePriority>,
    pub category: Option<CaseCategory>,
    /// Required to resolve: what was found and done; 3–2000 characters.
    pub resolution: Option<String>,
}

pub async fn update_case(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    input: CaseUpdate,
    ctx: &RequestContext,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let current: Option<(CaseStatus, Option<Uuid>)> = sqlx::query_as(
        "SELECT status, organization_id FROM support_cases WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((was, organization_id)) = current else {
        return Err(Error::NotFound("case"));
    };
    let status = input.status.unwrap_or(was);
    let resolution = clean(input.resolution.as_deref());
    let action = if status == CaseStatus::Resolved && was != CaseStatus::Resolved {
        let Some(r) = &resolution else {
            return Err(Error::validation(
                "resolution",
                "say what was found and done",
            ));
        };
        if !(3..=2000).contains(&r.chars().count()) {
            return Err(Error::validation(
                "resolution",
                "must be 3 to 2000 characters",
            ));
        }
        actions::CASE_RESOLVED
    } else if was == CaseStatus::Resolved && status != CaseStatus::Resolved {
        actions::CASE_REOPENED
    } else {
        actions::CASE_UPDATED
    };
    sqlx::query(
        "UPDATE support_cases
            SET status = $2,
                priority = COALESCE($3, priority),
                category = COALESCE($4, category),
                resolution = CASE WHEN $2 = 'resolved' THEN COALESCE(resolution, $5) END,
                resolved_by = CASE WHEN $2 = 'resolved' THEN COALESCE(resolved_by, $6) END,
                resolved_at = CASE WHEN $2 = 'resolved' THEN COALESCE(resolved_at, now()) END,
                updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(input.priority)
    .bind(input.category)
    .bind(&resolution)
    .bind(staff_id)
    .execute(&mut *tx)
    .await?;
    let mut event = AuditEvent::by_user(staff_id, action)
        .target("case", id)
        .context(ctx)
        .metadata(json!({
            "status": status,
            "priority": input.priority,
            "category": input.category,
        }));
    if let Some(org) = organization_id {
        event = event.organization(org);
    }
    kivanta_audit::record(&mut *tx, &event).await?;
    tx.commit().await?;
    Ok(())
}

/* ------------------------------------------------------------ assignments */

/// What a work item is, for titles, links and the audit log.
#[derive(Debug, Clone, sqlx::FromRow)]
struct TargetInfo {
    organization_id: Option<Uuid>,
    title: String,
    /// Still needs someone (case not resolved, verification waiting, flag
    /// open, payout or refund under review).
    open: bool,
}

async fn describe(
    conn: &mut PgConnection,
    target: WorkTarget,
    id: Uuid,
) -> Result<Option<TargetInfo>> {
    let sql = match target {
        WorkTarget::Case => {
            "SELECT organization_id, 'CASE-' || lpad(number::text, 6, '0') || ': ' || subject AS title,
                    status <> 'resolved' AS open
               FROM support_cases WHERE id = $1"
        }
        WorkTarget::Verification => {
            "SELECT v.organization_id, 'Verification of ' || o.name AS title,
                    v.status IN ('submitted', 'in_review') AS open
               FROM verification_records v JOIN organizations o ON o.id = v.organization_id
              WHERE v.id = $1"
        }
        WorkTarget::RiskFlag => {
            "SELECT organization_id, summary AS title, status = 'open' AS open
               FROM risk_flags WHERE id = $1"
        }
        WorkTarget::Payout => {
            "SELECT p.organization_id, 'Payout to ' || o.name AS title, p.status = 'review' AS open
               FROM payouts p JOIN organizations o ON o.id = p.organization_id WHERE p.id = $1"
        }
        WorkTarget::Refund => {
            "SELECT r.organization_id, 'Refund from ' || o.name AS title, r.status = 'review' AS open
               FROM refunds r JOIN organizations o ON o.id = r.organization_id WHERE r.id = $1"
        }
    };
    Ok(sqlx::query_as::<_, TargetInfo>(sql)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?)
}

/// Control page for a work item.
pub fn path(target: WorkTarget, id: Uuid) -> String {
    match target {
        WorkTarget::Case => format!("/admin/cases/{id}"),
        WorkTarget::Verification => format!("/admin/verification/{id}"),
        WorkTarget::RiskFlag => "/admin/risk".to_owned(),
        WorkTarget::Payout | WorkTarget::Refund => "/admin/payouts".to_owned(),
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Assignment {
    pub assigned_to: Uuid,
    pub assigned_to_name: String,
    pub assigned_by_name: String,
    pub assigned_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StaffNote {
    pub id: Uuid,
    pub author_id: Uuid,
    pub author_name: String,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

/// Who is working an item, and its notes (oldest first).
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct WorkItem {
    pub assignment: Option<Assignment>,
    pub notes: Vec<StaffNote>,
}

pub async fn work_item(pool: &PgPool, target: WorkTarget, id: Uuid) -> Result<WorkItem> {
    let mut conn = pool.acquire().await?;
    if describe(&mut conn, target, id).await?.is_none() {
        return Err(Error::NotFound("item"));
    }
    let assignment = sqlx::query_as::<_, Assignment>(
        "SELECT a.assigned_to, u.full_name AS assigned_to_name, b.full_name AS assigned_by_name, a.assigned_at
           FROM staff_assignments a
           JOIN users u ON u.id = a.assigned_to
           JOIN users b ON b.id = a.assigned_by
          WHERE a.target_type = $1 AND a.target_id = $2",
    )
    .bind(target)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let notes = sqlx::query_as::<_, StaffNote>(
        "SELECT n.id, n.author_id, u.full_name AS author_name, n.body, n.created_at
           FROM staff_notes n JOIN users u ON u.id = n.author_id
          WHERE n.target_type = $1 AND n.target_id = $2
          ORDER BY n.created_at, n.id",
    )
    .bind(target)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(WorkItem { assignment, notes })
}

/// Assignee and note count of every item of one kind that has either, so a
/// queue can show who is working each row.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct WorkSummary {
    pub target_id: Uuid,
    pub assigned_to: Option<Uuid>,
    pub assigned_to_name: Option<String>,
    pub note_count: i64,
}

pub async fn summaries(pool: &PgPool, target: WorkTarget) -> Result<Vec<WorkSummary>> {
    Ok(sqlx::query_as(
        "SELECT t.target_id, a.assigned_to, u.full_name AS assigned_to_name,
                (SELECT COUNT(*) FROM staff_notes n WHERE n.target_type = $1 AND n.target_id = t.target_id) AS note_count
           FROM (SELECT target_id FROM staff_assignments WHERE target_type = $1
                 UNION SELECT target_id FROM staff_notes WHERE target_type = $1) t
      LEFT JOIN staff_assignments a ON a.target_type = $1 AND a.target_id = t.target_id
      LEFT JOIN users u ON u.id = a.assigned_to",
    )
    .bind(target)
    .fetch_all(pool)
    .await?)
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct AssignInput {
    /// A staff member; null to unassign.
    pub assigned_to: Option<Uuid>,
}

/// Assigns (or unassigns) an item. Someone assigned by another staff member is
/// emailed.
pub async fn assign(
    pool: &PgPool,
    staff_id: Uuid,
    target: WorkTarget,
    id: Uuid,
    input: AssignInput,
    ctx: &RequestContext,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let info = describe(&mut tx, target, id)
        .await?
        .ok_or(Error::NotFound("item"))?;
    if let Some(user) = input.assigned_to {
        let staff: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM platform_role_assignments a JOIN users u ON u.id = a.user_id
                             WHERE a.user_id = $1 AND u.status = 'active')",
        )
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
        if !staff {
            return Err(Error::validation(
                "assigned_to",
                "must be an active staff member",
            ));
        }
        if !info.open {
            return Err(Error::PreconditionFailed(
                "this item is already finished".into(),
            ));
        }
        let previous: Option<Uuid> = sqlx::query_scalar(
            "SELECT assigned_to FROM staff_assignments WHERE target_type = $1 AND target_id = $2",
        )
        .bind(target)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if previous == Some(user) {
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO staff_assignments (target_type, target_id, assigned_to, assigned_by)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (target_type, target_id)
             DO UPDATE SET assigned_to = $3, assigned_by = $4, assigned_at = now()",
        )
        .bind(target)
        .bind(id)
        .bind(user)
        .bind(staff_id)
        .execute(&mut *tx)
        .await?;
        if user != staff_id {
            kivanta_outbox::enqueue(
                &mut *tx,
                NewEvent {
                    topic: topics::WORK_ASSIGNED,
                    aggregate_type: "staff_assignment",
                    aggregate_id: id,
                    organization_id: info.organization_id,
                    payload: json!({ "target_type": target, "target_id": id, "assigned_to": user }),
                },
            )
            .await?;
        }
    } else {
        let removed =
            sqlx::query("DELETE FROM staff_assignments WHERE target_type = $1 AND target_id = $2")
                .bind(target)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        if removed.rows_affected() == 0 {
            return Ok(());
        }
    }
    let action = if input.assigned_to.is_some() {
        actions::WORK_ASSIGNED
    } else {
        actions::WORK_UNASSIGNED
    };
    let mut event = AuditEvent::by_user(staff_id, action)
        .target(target.as_str(), id)
        .context(ctx)
        .metadata(json!({ "assigned_to": input.assigned_to }));
    if let Some(org) = info.organization_id {
        event = event.organization(org);
    }
    kivanta_audit::record(&mut *tx, &event).await?;
    touch_case(&mut tx, target, id).await?;
    tx.commit().await?;
    Ok(())
}

async fn touch_case(conn: &mut PgConnection, target: WorkTarget, id: Uuid) -> Result<()> {
    if target == WorkTarget::Case {
        sqlx::query("UPDATE support_cases SET updated_at = now() WHERE id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct NoteInput {
    /// 1–2000 characters. Staff only; never shown to the organisation.
    pub body: String,
}

/// Adds an internal note. Notes can't be edited or deleted.
pub async fn add_note(
    pool: &PgPool,
    staff_id: Uuid,
    target: WorkTarget,
    id: Uuid,
    input: NoteInput,
    ctx: &RequestContext,
) -> Result<Uuid> {
    let body = input.body.trim();
    if !(1..=2000).contains(&body.chars().count()) {
        return Err(Error::validation("body", "must be 1 to 2000 characters"));
    }
    let mut tx = pool.begin().await?;
    let info = describe(&mut tx, target, id)
        .await?
        .ok_or(Error::NotFound("item"))?;
    let note_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO staff_notes (id, target_type, target_id, author_id, body) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(note_id)
    .bind(target)
    .bind(id)
    .bind(staff_id)
    .bind(body)
    .execute(&mut *tx)
    .await?;
    // The note text stays out of the audit log; it lives in staff_notes.
    let mut event = AuditEvent::by_user(staff_id, actions::STAFF_NOTE_ADDED)
        .target(target.as_str(), id)
        .context(ctx)
        .metadata(json!({ "note_id": note_id }));
    if let Some(org) = info.organization_id {
        event = event.organization(org);
    }
    kivanta_audit::record(&mut *tx, &event).await?;
    touch_case(&mut tx, target, id).await?;
    tx.commit().await?;
    Ok(note_id)
}

/* ---------------------------------------------------------------- my work */

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct MyWorkItem {
    pub target_type: WorkTarget,
    pub target_id: Uuid,
    pub title: String,
    pub organization_id: Option<Uuid>,
    pub organization_name: Option<String>,
    /// Control page to open.
    pub path: String,
    pub assigned_by_name: String,
    pub assigned_at: DateTime<Utc>,
}

/// Unfinished items assigned to `staff_id`, oldest assignment first. Finished
/// items (resolved cases, decided reviews) drop off without being unassigned.
pub async fn my_work(pool: &PgPool, staff_id: Uuid) -> Result<Vec<MyWorkItem>> {
    let rows: Vec<(WorkTarget, Uuid, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT a.target_type, a.target_id, b.full_name, a.assigned_at
           FROM staff_assignments a JOIN users b ON b.id = a.assigned_by
          WHERE a.assigned_to = $1
          ORDER BY a.assigned_at",
    )
    .bind(staff_id)
    .fetch_all(pool)
    .await?;
    let mut conn = pool.acquire().await?;
    let mut items = Vec::new();
    for (target, id, assigned_by_name, assigned_at) in rows {
        let Some(info) = describe(&mut conn, target, id).await? else {
            continue;
        };
        if !info.open {
            continue;
        }
        let organization_name: Option<String> = match info.organization_id {
            Some(org) => {
                sqlx::query_scalar("SELECT name FROM organizations WHERE id = $1")
                    .bind(org)
                    .fetch_optional(&mut *conn)
                    .await?
            }
            None => None,
        };
        items.push(MyWorkItem {
            target_type: target,
            target_id: id,
            title: info.title,
            organization_id: info.organization_id,
            organization_name,
            path: path(target, id),
            assigned_by_name,
            assigned_at,
        });
    }
    Ok(items)
}

/// Active staff, for the assignee picker.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Assignee {
    pub user_id: Uuid,
    pub full_name: String,
}

pub async fn assignees(pool: &PgPool) -> Result<Vec<Assignee>> {
    Ok(sqlx::query_as(
        "SELECT DISTINCT u.id AS user_id, u.full_name
           FROM platform_role_assignments a JOIN users u ON u.id = a.user_id
          WHERE u.status = 'active'
          ORDER BY u.full_name",
    )
    .fetch_all(pool)
    .await?)
}

/// What the worker needs to email the assignee. `None` when the item was
/// reassigned, unassigned or finished before the email went.
pub struct AssignmentEmail {
    pub email: String,
    pub full_name: String,
    pub assigned_by_name: String,
    pub title: String,
    pub path: String,
}

pub async fn assignment_email(
    pool: &PgPool,
    target: WorkTarget,
    id: Uuid,
    assigned_to: Uuid,
) -> Result<Option<AssignmentEmail>> {
    let mut conn = pool.acquire().await?;
    let row: Option<(String, String, String)> = sqlx::query_as(&format!(
        "SELECT u.email, u.full_name, b.full_name
           FROM staff_assignments a
           JOIN users u ON u.id = a.assigned_to
           JOIN users b ON b.id = a.assigned_by
          WHERE a.target_type = $1 AND a.target_id = $2 AND a.assigned_to = $3 AND u.status = 'active'
            AND {}",
        kivanta_identity::notification_prefs::email_allowed_sql(
            "u.id",
            kivanta_identity::notification_prefs::NotificationCategory::WorkAssignments,
        )
    ))
    .bind(target)
    .bind(id)
    .bind(assigned_to)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((email, full_name, assigned_by_name)) = row else {
        return Ok(None);
    };
    let Some(info) = describe(&mut conn, target, id).await? else {
        return Ok(None);
    };
    if !info.open {
        return Ok(None);
    }
    Ok(Some(AssignmentEmail {
        email,
        full_name,
        assigned_by_name,
        title: info.title,
        path: path(target, id),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_references_are_padded() {
        assert_eq!(case_reference(7), "CASE-000007");
        assert_eq!(case_reference(1234567), "CASE-1234567");
    }

    #[test]
    fn paths_point_at_control_pages() {
        let id = Uuid::nil();
        assert_eq!(path(WorkTarget::Case, id), format!("/admin/cases/{id}"));
        assert_eq!(path(WorkTarget::Refund, id), "/admin/payouts");
    }
}
