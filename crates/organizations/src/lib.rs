//! Organizations (tenants) and memberships, plus the onboarding flow that creates
//! them. An organization is either a `developer` organization (integrates through
//! APIs) or a `business` organization (uses no-code tools); a user may belong to
//! several organizations with a different role in each.

pub mod admin;
pub mod branches;
pub mod invitations;
pub mod members;
pub mod onboarding;
pub mod profile;
pub mod security;
pub mod staff_invitations;
pub mod verification;

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission, roles};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum, validation::slugify};
use kivanta_outbox::{NewEvent, topics};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

text_enum! {
    pub enum OrganizationKind {
        Developer => "developer",
        Business => "business",
    }
}

text_enum! {
    /// Never set to `verified` automatically — only by a platform reviewer.
    pub enum VerificationStatus {
        Unverified => "unverified",
        Pending => "pending",
        Verified => "verified",
        Rejected => "rejected",
    }
}

text_enum! {
    pub enum OrganizationStatus {
        Active => "active",
        Suspended => "suspended",
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Organization {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub kind: OrganizationKind,
    pub country_code: String,
    pub status: OrganizationStatus,
    pub verification_status: VerificationStatus,
    #[schema(value_type = std::collections::HashMap<String, String>)]
    pub profile: Value,
    /// Owners require two-factor sign-in for every member.
    pub mfa_required: bool,
    pub created_at: DateTime<Utc>,
}

pub(crate) const ORG_COLUMNS: &str = "o.id, o.name, o.slug, o.kind, o.country_code, o.status, o.verification_status, o.profile, o.mfa_required_at IS NOT NULL AS mfa_required, o.created_at";

/// An organization together with the caller's role in it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OrganizationMembership {
    #[sqlx(flatten)]
    pub organization: Organization,
    pub role: String,
}

pub(crate) struct NewOrganization<'a> {
    pub name: &'a str,
    pub kind: OrganizationKind,
    pub country_code: &'a str,
    pub profile: Value,
}

/// Creates an organization and makes `owner_id` its owner, inside `conn`'s transaction.
pub(crate) async fn insert_with_owner(
    conn: &mut PgConnection,
    owner_id: Uuid,
    new: NewOrganization<'_>,
    ctx: &RequestContext,
) -> Result<Organization> {
    let base = slugify(new.name);
    let mut org = None;
    for attempt in 0..5 {
        let slug = if attempt == 0 {
            base.clone()
        } else {
            format!("{base}-{}", &Uuid::new_v4().simple().to_string()[..6])
        };
        org = sqlx::query_as::<_, Organization>(&format!(
            "INSERT INTO organizations AS o (id, name, slug, kind, country_code, profile, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (slug) DO NOTHING
             RETURNING {ORG_COLUMNS}"
        ))
        .bind(Uuid::now_v7())
        .bind(new.name.trim())
        .bind(&slug)
        .bind(new.kind)
        .bind(new.country_code)
        .bind(&new.profile)
        .bind(owner_id)
        .fetch_optional(&mut *conn)
        .await?;
        if org.is_some() {
            break;
        }
    }
    let org =
        org.ok_or_else(|| Error::Conflict("could not allocate an organization slug".into()))?;

    sqlx::query(
        "INSERT INTO organization_members (organization_id, user_id, role_id)
         SELECT $1, $2, id FROM roles WHERE key = $3 AND scope = 'organization'",
    )
    .bind(org.id)
    .bind(owner_id)
    .bind(roles::ORG_OWNER)
    .execute(&mut *conn)
    .await?;

    kivanta_audit::record(
        &mut *conn,
        &AuditEvent::by_user(owner_id, actions::ORGANIZATION_CREATED)
            .organization(org.id)
            .target("organization", org.id)
            .context(ctx)
            .metadata(json!({ "kind": org.kind, "name": org.name })),
    )
    .await?;
    kivanta_outbox::enqueue(
        &mut *conn,
        NewEvent {
            topic: topics::ORGANIZATION_CREATED,
            aggregate_type: "organization",
            aggregate_id: org.id,
            organization_id: Some(org.id),
            payload: json!({ "kind": org.kind }),
        },
    )
    .await?;
    Ok(org)
}

/// Organizations the user is an active member of.
pub async fn list_for_user(pool: &PgPool, user_id: Uuid) -> Result<Vec<OrganizationMembership>> {
    Ok(sqlx::query_as::<_, OrganizationMembership>(&format!(
        "SELECT {ORG_COLUMNS}, r.key AS role
           FROM organization_members m
           JOIN organizations o ON o.id = m.organization_id
           JOIN roles r ON r.id = m.role_id
          WHERE m.user_id = $1 AND m.status = 'active' AND o.deleted_at IS NULL
          ORDER BY o.created_at"
    ))
    .bind(user_id)
    .fetch_all(pool)
    .await?)
}

pub async fn get(pool: &PgPool, access: &MembershipAccess) -> Result<Organization> {
    access.require(Permission::OrganizationRead)?;
    sqlx::query_as::<_, Organization>(&format!(
        "SELECT {ORG_COLUMNS} FROM organizations o WHERE o.id = $1 AND o.deleted_at IS NULL"
    ))
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("organization"))
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Member {
    pub user_id: Uuid,
    pub full_name: String,
    pub email: String,
    pub role: String,
    pub status: String,
    /// Two-factor sign-in is on for this member.
    pub mfa_enabled: bool,
    pub joined_at: DateTime<Utc>,
}

pub async fn list_members(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<Member>> {
    access.require(Permission::MembersRead)?;
    Ok(sqlx::query_as::<_, Member>(
        "SELECT u.id AS user_id, u.full_name, u.email, r.key AS role, m.status,
                u.totp_enabled_at IS NOT NULL AS mfa_enabled, m.created_at AS joined_at
           FROM organization_members m
           JOIN users u ON u.id = m.user_id
           JOIN roles r ON r.id = m.role_id
          WHERE m.organization_id = $1 AND m.status <> 'removed'
          ORDER BY m.created_at",
    )
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?)
}

/// Platform-wide listing for administrators. Callers must authorise first.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OrganizationAdminView {
    #[sqlx(flatten)]
    pub organization: Organization,
    pub member_count: i64,
    pub project_count: i64,
    /// When an owner closed it; closed organisations are listed too.
    pub closed_at: Option<chrono::DateTime<chrono::Utc>>,
}

text_enum! {
    /// Status filter for Control's organisation list.
    pub enum OrganizationListStatus {
        Active => "active",
        Suspended => "suspended",
        Closed => "closed",
    }
}

/// Control's organisation list: newest first, paged with `before`.
#[derive(Debug, Clone, Default, serde::Deserialize, utoipa::IntoParams)]
pub struct OrganizationListFilter {
    /// Name, slug, organisation id, or an owner's email.
    pub search: Option<String>,
    pub status: Option<OrganizationListStatus>,
    pub kind: Option<OrganizationKind>,
    /// Only organisations created before this (the last row's `created_at`).
    pub before: Option<chrono::DateTime<chrono::Utc>>,
    /// 1–200, default 50.
    pub limit: Option<i64>,
    /// Deprecated: use `before`.
    pub offset: Option<i64>,
}

pub async fn admin_list(
    pool: &PgPool,
    filter: &OrganizationListFilter,
) -> Result<Vec<OrganizationAdminView>> {
    let search = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    Ok(sqlx::query_as::<_, OrganizationAdminView>(&format!(
        "SELECT {ORG_COLUMNS},
                (SELECT count(*) FROM organization_members m
                  WHERE m.organization_id = o.id AND m.status = 'active') AS member_count,
                (SELECT count(*) FROM projects p WHERE p.organization_id = o.id) AS project_count,
                o.deleted_at AS closed_at
           FROM organizations o
          WHERE ($1::text IS NULL OR o.name ILIKE $2 OR o.slug ILIKE $2 OR o.id::text = $1
                 OR EXISTS (SELECT 1 FROM organization_members m JOIN users u ON u.id = m.user_id
                             WHERE m.organization_id = o.id AND u.email = lower($1)))
            AND CASE $3::text
                  WHEN 'closed' THEN o.deleted_at IS NOT NULL
                  WHEN 'active' THEN o.deleted_at IS NULL AND o.status = 'active'
                  WHEN 'suspended' THEN o.deleted_at IS NULL AND o.status = 'suspended'
                  ELSE TRUE END
            AND ($4::text IS NULL OR o.kind = $4)
            AND ($5::timestamptz IS NULL OR o.created_at < $5)
          ORDER BY o.created_at DESC
          LIMIT $6 OFFSET $7"
    ))
    .bind(search)
    .bind(search.map(kivanta_core::validation::like_pattern))
    .bind(filter.status)
    .bind(filter.kind)
    .bind(filter.before)
    .bind(filter.limit.unwrap_or(50).clamp(1, 200))
    .bind(filter.offset.unwrap_or(0).max(0))
    .fetch_all(pool)
    .await?)
}
