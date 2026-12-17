//! Verification (KYC/KYB): documents, submission and review.
//!
//! Organisation side: upload the required documents while the verification is
//! `not_started` or `rejected`, then submit. Kivanta side (platform reviewers):
//! review the queue, open documents (audited) and approve or reject with a
//! reason. Nothing is ever approved automatically, and reviewers can't decide on
//! an organisation they belong to.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use kivanta_outbox::{NewEvent, topics};
use kivanta_storage::{DocumentType, MAX_DOCUMENT_BYTES, ObjectStore};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::OrganizationKind;

text_enum! {
    pub enum VerificationKind {
        /// A registered business.
        BusinessKyb => "business_kyb",
        /// A developer organisation, verified through its owner.
        IndividualKyc => "individual_kyc",
    }
}

text_enum! {
    pub enum ReviewStatus {
        NotStarted => "not_started",
        Submitted => "submitted",
        InReview => "in_review",
        Approved => "approved",
        Rejected => "rejected",
        Expired => "expired",
    }
}

impl ReviewStatus {
    /// Documents can change only before submission or after a rejection.
    pub fn editable(self) -> bool {
        matches!(self, Self::NotStarted | Self::Rejected)
    }
}

text_enum! {
    pub enum DocumentKind {
        CertificateOfRegistration => "certificate_of_registration",
        TinCertificate => "tin_certificate",
        RepresentativeId => "representative_id",
        ProofOfAddress => "proof_of_address",
        OwnerId => "owner_id",
        CompanyRegistration => "company_registration",
    }
}

impl DocumentKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::CertificateOfRegistration => "Certificate of registration",
            Self::TinCertificate => "TIN certificate",
            Self::RepresentativeId => "Representative's ID",
            Self::ProofOfAddress => "Proof of address",
            Self::OwnerId => "Owner's national ID or passport",
            Self::CompanyRegistration => "Company registration",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::CertificateOfRegistration => {
                "Certificate of incorporation or business name registration from URSB."
            }
            Self::TinCertificate => {
                "Your business's Tax Identification Number certificate from URA."
            }
            Self::RepresentativeId => {
                "National ID or passport of the person authorised to act for the business."
            }
            Self::ProofOfAddress => {
                "A utility bill, lease or bank statement from the last 3 months."
            }
            Self::OwnerId => "National ID or passport of the account owner.",
            Self::CompanyRegistration => {
                "If you integrate on behalf of a company, its registration certificate."
            }
        }
    }
}

/// (document, required) per verification kind.
pub fn requirements(kind: VerificationKind) -> &'static [(DocumentKind, bool)] {
    match kind {
        VerificationKind::BusinessKyb => &[
            (DocumentKind::CertificateOfRegistration, true),
            (DocumentKind::TinCertificate, true),
            (DocumentKind::RepresentativeId, true),
            (DocumentKind::ProofOfAddress, false),
        ],
        VerificationKind::IndividualKyc => &[
            (DocumentKind::OwnerId, true),
            (DocumentKind::CompanyRegistration, false),
        ],
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct VerificationDocument {
    pub id: Uuid,
    pub kind: DocumentKind,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub uploaded_at: DateTime<Utc>,
    pub uploaded_by_name: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct DocumentRequirement {
    pub kind: DocumentKind,
    pub label: &'static str,
    pub description: &'static str,
    pub required: bool,
    pub document: Option<VerificationDocument>,
}

/// The organisation's view of its verification.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Verification {
    pub id: Uuid,
    pub kind: VerificationKind,
    pub status: ReviewStatus,
    pub submitted_at: Option<DateTime<Utc>>,
    pub reviewed_at: Option<DateTime<Utc>>,
    /// The reason given when the verification was rejected.
    pub rejection_reason: Option<String>,
    pub requirements: Vec<DocumentRequirement>,
    /// True when documents can be added or replaced.
    pub editable: bool,
    /// True when every required document is present and the verification is editable.
    pub can_submit: bool,
}

#[derive(sqlx::FromRow)]
struct RecordRow {
    id: Uuid,
    kind: VerificationKind,
    status: ReviewStatus,
    submitted_at: Option<DateTime<Utc>>,
    reviewed_at: Option<DateTime<Utc>>,
    reviewer_notes: Option<String>,
}

const RECORD_COLUMNS: &str = "id, kind, status, submitted_at, reviewed_at, reviewer_notes";

const DOCUMENT_SELECT: &str =
    "SELECT d.id, d.kind, d.file_name, d.content_type, d.size_bytes, d.uploaded_at, \
                               u.full_name AS uploaded_by_name
                               FROM verification_documents d JOIN users u ON u.id = d.uploaded_by";

/// Returns the organisation's verification record, creating it if needed.
async fn ensure_record(conn: &mut PgConnection, organization_id: Uuid) -> Result<RecordRow> {
    let kind: OrganizationKind = sqlx::query_scalar("SELECT kind FROM organizations WHERE id = $1")
        .bind(organization_id)
        .fetch_one(&mut *conn)
        .await?;
    let verification_kind = match kind {
        OrganizationKind::Business => VerificationKind::BusinessKyb,
        OrganizationKind::Developer => VerificationKind::IndividualKyc,
    };
    sqlx::query(
        "INSERT INTO verification_records (id, organization_id, kind) VALUES ($1, $2, $3)
         ON CONFLICT (organization_id) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(organization_id)
    .bind(verification_kind)
    .execute(&mut *conn)
    .await?;
    Ok(sqlx::query_as::<_, RecordRow>(&format!(
        "SELECT {RECORD_COLUMNS} FROM verification_records WHERE organization_id = $1"
    ))
    .bind(organization_id)
    .fetch_one(&mut *conn)
    .await?)
}

async fn current_documents(
    conn: &mut PgConnection,
    record_id: Uuid,
) -> Result<Vec<VerificationDocument>> {
    Ok(sqlx::query_as::<_, VerificationDocument>(&format!(
        "{DOCUMENT_SELECT} WHERE d.verification_record_id = $1 AND d.superseded_at IS NULL ORDER BY d.uploaded_at"
    ))
    .bind(record_id)
    .fetch_all(&mut *conn)
    .await?)
}

fn assemble(record: RecordRow, documents: Vec<VerificationDocument>) -> Verification {
    let editable = record.status.editable();
    let requirements: Vec<DocumentRequirement> = requirements(record.kind)
        .iter()
        .map(|&(kind, required)| DocumentRequirement {
            kind,
            label: kind.label(),
            description: kind.description(),
            required,
            document: documents.iter().find(|d| d.kind == kind).cloned(),
        })
        .collect();
    let complete = requirements
        .iter()
        .all(|r| !r.required || r.document.is_some());
    Verification {
        id: record.id,
        kind: record.kind,
        status: record.status,
        submitted_at: record.submitted_at,
        reviewed_at: record.reviewed_at,
        rejection_reason: (record.status == ReviewStatus::Rejected)
            .then_some(record.reviewer_notes)
            .flatten(),
        requirements,
        editable,
        can_submit: editable && complete,
    }
}

pub async fn get(pool: &PgPool, access: &MembershipAccess) -> Result<Verification> {
    access.require(Permission::OrganizationRead)?;
    let mut conn = pool.acquire().await?;
    let record = ensure_record(&mut conn, access.organization_id).await?;
    let documents = current_documents(&mut conn, record.id).await?;
    Ok(assemble(record, documents))
}

pub struct Upload<'a> {
    pub kind: DocumentKind,
    pub file_name: &'a str,
    pub bytes: &'a [u8],
}

/// Stores a document, replacing any current document of the same kind.
pub async fn upload(
    pool: &PgPool,
    store: &dyn ObjectStore,
    access: &MembershipAccess,
    upload: Upload<'_>,
    ctx: &RequestContext,
) -> Result<VerificationDocument> {
    access.require(Permission::VerificationSubmit)?;
    if upload.bytes.is_empty() {
        return Err(Error::validation("file", "the file is empty"));
    }
    if upload.bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(Error::validation("file", "files can be up to 10 MB"));
    }
    let document_type = DocumentType::sniff(upload.bytes)
        .ok_or_else(|| Error::validation("file", "upload a PDF, JPG or PNG file"))?;
    let file_name: String = upload
        .file_name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\'))
        .take(200)
        .collect();
    let file_name = if file_name.trim().is_empty() {
        "document".to_owned()
    } else {
        file_name
    };

    let mut tx = pool.begin().await?;
    let record = ensure_record(&mut tx, access.organization_id).await?;
    if !record.status.editable() {
        return Err(Error::PreconditionFailed(
            "documents can't be changed while the verification is under review or approved".into(),
        ));
    }
    if !requirements(record.kind)
        .iter()
        .any(|(k, _)| *k == upload.kind)
    {
        return Err(Error::validation(
            "kind",
            "this document isn't needed for your verification",
        ));
    }

    let id = Uuid::now_v7();
    let storage_key = format!("verification/{}/{id}", access.organization_id);
    sqlx::query(
        "UPDATE verification_documents SET superseded_at = now()
          WHERE verification_record_id = $1 AND kind = $2 AND superseded_at IS NULL",
    )
    .bind(record.id)
    .bind(upload.kind)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO verification_documents
            (id, verification_record_id, organization_id, kind, file_name, content_type, size_bytes, sha256, storage_key, uploaded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(record.id)
    .bind(access.organization_id)
    .bind(upload.kind)
    .bind(&file_name)
    .bind(document_type.content_type())
    .bind(upload.bytes.len() as i64)
    .bind(kivanta_storage::sha256(upload.bytes))
    .bind(&storage_key)
    .bind(access.user_id)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::VERIFICATION_DOCUMENT_UPLOADED)
            .organization(access.organization_id)
            .target("verification_document", id)
            .context(ctx)
            .metadata(json!({ "kind": upload.kind, "size_bytes": upload.bytes.len() })),
    )
    .await?;
    // Store the file before committing: a failed write leaves no dangling row.
    store
        .put(&storage_key, upload.bytes)
        .await
        .map_err(Error::internal)?;
    let document =
        sqlx::query_as::<_, VerificationDocument>(&format!("{DOCUMENT_SELECT} WHERE d.id = $1"))
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(document)
}

pub async fn remove_document(
    pool: &PgPool,
    access: &MembershipAccess,
    document_id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    access.require(Permission::VerificationSubmit)?;
    let mut tx = pool.begin().await?;
    let record = ensure_record(&mut tx, access.organization_id).await?;
    if !record.status.editable() {
        return Err(Error::PreconditionFailed(
            "documents can't be changed while the verification is under review or approved".into(),
        ));
    }
    let updated = sqlx::query(
        "UPDATE verification_documents SET superseded_at = now()
          WHERE id = $1 AND organization_id = $2 AND superseded_at IS NULL",
    )
    .bind(document_id)
    .bind(access.organization_id)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("document"));
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::VERIFICATION_DOCUMENT_REMOVED)
            .organization(access.organization_id)
            .target("verification_document", document_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Submits the verification for review. All required documents must be present.
pub async fn submit(
    pool: &PgPool,
    access: &MembershipAccess,
    ctx: &RequestContext,
) -> Result<Verification> {
    access.require(Permission::VerificationSubmit)?;
    let mut tx = pool.begin().await?;
    let record = ensure_record(&mut tx, access.organization_id).await?;
    let documents = current_documents(&mut tx, record.id).await?;
    let view = assemble(record, documents);
    if !view.editable {
        return Err(Error::PreconditionFailed(
            "this verification has already been submitted".into(),
        ));
    }
    if !view.can_submit {
        return Err(Error::PreconditionFailed(
            "upload every required document before submitting".into(),
        ));
    }
    sqlx::query(
        "UPDATE verification_records
            SET status = 'submitted', submitted_by = $2, submitted_at = now(),
                reviewed_by = NULL, reviewed_at = NULL
          WHERE id = $1",
    )
    .bind(view.id)
    .bind(access.user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE organizations SET verification_status = 'pending' WHERE id = $1")
        .bind(access.organization_id)
        .execute(&mut *tx)
        .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::VERIFICATION_SUBMITTED)
            .organization(access.organization_id)
            .target("verification", view.id)
            .context(ctx),
    )
    .await?;
    let record = sqlx::query_as::<_, RecordRow>(&format!(
        "SELECT {RECORD_COLUMNS} FROM verification_records WHERE id = $1"
    ))
    .bind(view.id)
    .fetch_one(&mut *tx)
    .await?;
    let documents = current_documents(&mut tx, record.id).await?;
    tx.commit().await?;
    Ok(assemble(record, documents))
}

/* --------------------------------------------------------------------------
 * Platform review (callers must check platform permissions first)
 * ------------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct VerificationQueueItem {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub organization_name: String,
    pub organization_kind: OrganizationKind,
    pub kind: VerificationKind,
    pub status: ReviewStatus,
    pub documents_uploaded: i64,
    pub documents_required: i64,
    pub submitted_at: Option<DateTime<Utc>>,
    pub reviewed_at: Option<DateTime<Utc>>,
}

const QUEUE_SELECT: &str = "SELECT v.id, v.organization_id, o.name AS organization_name, o.kind AS organization_kind,
        v.kind, v.status,
        (SELECT count(*) FROM verification_documents d WHERE d.verification_record_id = v.id AND d.superseded_at IS NULL
           AND d.kind = ANY(CASE v.kind WHEN 'business_kyb' THEN ARRAY['certificate_of_registration', 'tin_certificate', 'representative_id'] ELSE ARRAY['owner_id'] END)) AS documents_uploaded,
        CASE v.kind WHEN 'business_kyb' THEN 3 ELSE 1 END::bigint AS documents_required,
        v.submitted_at, v.reviewed_at
   FROM verification_records v JOIN organizations o ON o.id = v.organization_id";

text_enum! {
    /// Queue filters for reviewers.
    pub enum QueueFilter {
        Waiting => "waiting",
        Approved => "approved",
        Rejected => "rejected",
    }
}

pub async fn queue(pool: &PgPool, filter: QueueFilter) -> Result<Vec<VerificationQueueItem>> {
    let (statuses, order) = match filter {
        QueueFilter::Waiting => ("('submitted', 'in_review')", "v.submitted_at ASC"),
        QueueFilter::Approved => ("('approved')", "v.reviewed_at DESC"),
        QueueFilter::Rejected => ("('rejected')", "v.reviewed_at DESC"),
    };
    Ok(sqlx::query_as::<_, VerificationQueueItem>(&format!(
        "{QUEUE_SELECT} WHERE v.status IN {statuses} AND o.deleted_at IS NULL ORDER BY {order} LIMIT 200"
    ))
    .fetch_all(pool)
    .await?)
}

/// Verifications waiting for a decision.
pub async fn waiting_count(pool: &PgPool) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM verification_records WHERE status IN ('submitted', 'in_review')",
    )
    .fetch_one(pool)
    .await?)
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct VerificationReview {
    #[serde(flatten)]
    pub item: VerificationQueueItem,
    pub country_code: String,
    #[schema(value_type = std::collections::HashMap<String, String>)]
    pub organization_profile: Value,
    pub organization_created_at: DateTime<Utc>,
    pub owner_name: String,
    pub owner_email: String,
    pub submitted_by_name: Option<String>,
    pub reviewed_by_name: Option<String>,
    pub reviewer_notes: Option<String>,
    pub requirements: Vec<DocumentRequirement>,
}

pub async fn review_detail(pool: &PgPool, id: Uuid) -> Result<VerificationReview> {
    let item =
        sqlx::query_as::<_, VerificationQueueItem>(&format!("{QUEUE_SELECT} WHERE v.id = $1"))
            .bind(id)
            .fetch_optional(pool)
            .await?
            .ok_or(Error::NotFound("verification"))?;
    #[allow(clippy::type_complexity)]
    let extra: (
        String,
        Value,
        DateTime<Utc>,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT o.country_code, o.profile, o.created_at, owner.full_name, owner.email,
                submitter.full_name, reviewer.full_name, v.reviewer_notes
           FROM verification_records v
           JOIN organizations o ON o.id = v.organization_id
           JOIN users owner ON owner.id = o.created_by
      LEFT JOIN users submitter ON submitter.id = v.submitted_by
      LEFT JOIN users reviewer ON reviewer.id = v.reviewed_by
          WHERE v.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    let mut conn = pool.acquire().await?;
    let documents = current_documents(&mut conn, id).await?;
    let requirements = requirements(item.kind)
        .iter()
        .map(|&(kind, required)| DocumentRequirement {
            kind,
            label: kind.label(),
            description: kind.description(),
            required,
            document: documents.iter().find(|d| d.kind == kind).cloned(),
        })
        .collect();
    Ok(VerificationReview {
        item,
        country_code: extra.0,
        organization_profile: extra.1,
        organization_created_at: extra.2,
        owner_name: extra.3,
        owner_email: extra.4,
        submitted_by_name: extra.5,
        reviewed_by_name: extra.6,
        reviewer_notes: extra.7,
        requirements,
    })
}

pub struct DocumentFile {
    pub file_name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Returns a document's content for a reviewer and records that it was viewed.
pub async fn open_document(
    pool: &PgPool,
    store: &dyn ObjectStore,
    reviewer_id: Uuid,
    verification_id: Uuid,
    document_id: Uuid,
    ctx: &RequestContext,
) -> Result<DocumentFile> {
    let row: Option<(String, String, String, Uuid)> = sqlx::query_as(
        "SELECT file_name, content_type, storage_key, organization_id FROM verification_documents
          WHERE id = $1 AND verification_record_id = $2",
    )
    .bind(document_id)
    .bind(verification_id)
    .fetch_optional(pool)
    .await?;
    let (file_name, content_type, storage_key, organization_id) =
        row.ok_or(Error::NotFound("document"))?;
    let bytes = store.get(&storage_key).await.map_err(|e| match e {
        kivanta_storage::StorageError::NotFound => Error::NotFound("document"),
        other => Error::internal(other),
    })?;
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(reviewer_id, actions::VERIFICATION_DOCUMENT_VIEWED)
            .organization(organization_id)
            .target("verification_document", document_id)
            .context(ctx),
    )
    .await?;
    Ok(DocumentFile {
        file_name,
        content_type,
        bytes,
    })
}

text_enum! {
    pub enum Decision {
        Approve => "approve",
        Reject => "reject",
    }
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct DecisionInput {
    pub decision: Decision,
    /// Required when rejecting; shown to the organisation.
    pub reason: Option<String>,
}

/// Approves or rejects a submitted verification.
pub async fn decide(
    pool: &PgPool,
    reviewer_id: Uuid,
    id: Uuid,
    input: DecisionInput,
    ctx: &RequestContext,
) -> Result<VerificationQueueItem> {
    let reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty());
    if input.decision == Decision::Reject {
        match reason {
            None => {
                return Err(Error::validation(
                    "reason",
                    "explain what the organisation needs to fix",
                ));
            }
            Some(r) if r.chars().count() > 1000 => {
                return Err(Error::validation(
                    "reason",
                    "must be at most 1000 characters",
                ));
            }
            Some(_) => {}
        }
    }
    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, ReviewStatus)> = sqlx::query_as(
        "SELECT organization_id, status FROM verification_records WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (organization_id, status) = row.ok_or(Error::NotFound("verification"))?;
    if !matches!(status, ReviewStatus::Submitted | ReviewStatus::InReview) {
        return Err(Error::PreconditionFailed(
            "only submitted verifications can be decided".into(),
        ));
    }
    let conflict: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM organization_members WHERE organization_id = $1 AND user_id = $2 AND status = 'active')",
    )
    .bind(organization_id)
    .bind(reviewer_id)
    .fetch_one(&mut *tx)
    .await?;
    if conflict {
        return Err(Error::Forbidden);
    }

    let (record_status, org_status, action) = match input.decision {
        Decision::Approve => ("approved", "verified", actions::VERIFICATION_APPROVED),
        Decision::Reject => ("rejected", "rejected", actions::VERIFICATION_REJECTED),
    };
    sqlx::query(
        "UPDATE verification_records SET status = $2, reviewed_by = $3, reviewed_at = now(), reviewer_notes = $4 WHERE id = $1",
    )
    .bind(id)
    .bind(record_status)
    .bind(reviewer_id)
    .bind(reason)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE organizations SET verification_status = $2 WHERE id = $1")
        .bind(organization_id)
        .bind(org_status)
        .execute(&mut *tx)
        .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(reviewer_id, action)
            .organization(organization_id)
            .target("verification", id)
            .context(ctx),
    )
    .await?;
    kivanta_outbox::enqueue(
        &mut *tx,
        NewEvent {
            topic: topics::VERIFICATION_DECIDED,
            aggregate_type: "verification",
            aggregate_id: id,
            organization_id: Some(organization_id),
            payload: json!({ "verification_id": id }),
        },
    )
    .await?;
    let item =
        sqlx::query_as::<_, VerificationQueueItem>(&format!("{QUEUE_SELECT} WHERE v.id = $1"))
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(item)
}

/// What the worker needs to email the organisation about a decision.
pub struct DecisionEmail {
    pub organization_name: String,
    pub organization_kind: OrganizationKind,
    pub approved: bool,
    pub reason: Option<String>,
    /// Active owners and admins: (email, full name).
    pub recipients: Vec<(String, String)>,
}

pub async fn decision_email(pool: &PgPool, id: Uuid) -> Result<Option<DecisionEmail>> {
    let row: Option<(String, OrganizationKind, ReviewStatus, Option<String>, Uuid)> = sqlx::query_as(
        "SELECT o.name, o.kind, v.status, v.reviewer_notes, o.id
           FROM verification_records v JOIN organizations o ON o.id = v.organization_id WHERE v.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some((organization_name, organization_kind, status, reason, organization_id)) = row else {
        return Ok(None);
    };
    if !matches!(status, ReviewStatus::Approved | ReviewStatus::Rejected) {
        return Ok(None);
    }
    let recipients: Vec<(String, String)> = sqlx::query_as(
        "SELECT u.email, u.full_name FROM organization_members m
           JOIN users u ON u.id = m.user_id JOIN roles r ON r.id = m.role_id
          WHERE m.organization_id = $1 AND m.status = 'active' AND r.key IN ('org_owner', 'org_admin')",
    )
    .bind(organization_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(DecisionEmail {
        organization_name,
        organization_kind,
        approved: status == ReviewStatus::Approved,
        reason,
        recipients,
    }))
}
