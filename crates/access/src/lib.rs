//! Authorization.
//!
//! Two independent scopes:
//! - **Organization scope** — a user's role inside one organization (tenant).
//!   [`require_org_permission`] returns a [`MembershipAccess`] value which is the
//!   *only* way service functions learn which organization they act on. Services
//!   never accept a raw, client-supplied organization id.
//! - **Platform scope** — Kivanta staff (super admins, support). Platform roles are
//!   stored separately and never grant organization membership implicitly.
//!
//! Non-members receive `NotFound` rather than `Forbidden`, so the existence of
//! other tenants' resources is not disclosed.

use std::collections::BTreeSet;

use kivanta_core::{Error, Result, text_enum};
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

text_enum! {
    /// Organization-scoped permissions (seeded in migration 0007).
    pub enum Permission {
        OrganizationRead => "organization.read",
        OrganizationUpdate => "organization.update",
        MembersRead => "members.read",
        MembersManage => "members.manage",
        ProjectsRead => "projects.read",
        ProjectsManage => "projects.manage",
        ApiKeysRead => "api_keys.read",
        ApiKeysManage => "api_keys.manage",
        WebhooksRead => "webhooks.read",
        WebhooksManage => "webhooks.manage",
        TransactionsRead => "transactions.read",
        PaymentsCreate => "payments.create",
        NotificationsRead => "notifications.read",
        NotificationsManage => "notifications.manage",
        CreditsRead => "credits.read",
        CreditsManage => "credits.manage",
        BillingRead => "billing.read",
        BillingManage => "billing.manage",
        PayoutsRead => "payouts.read",
        PayoutsManage => "payouts.manage",
        RefundsManage => "refunds.manage",
        VerificationSubmit => "verification.submit",
        AuditRead => "audit.read",
    }
}

text_enum! {
    /// Platform-scoped permissions for Kivanta staff.
    pub enum PlatformPermission {
        UsersRead => "platform.users.read",
        UsersManage => "platform.users.manage",
        OrganizationsRead => "platform.organizations.read",
        OrganizationsManage => "platform.organizations.manage",
        VerificationReview => "platform.verification.review",
        ProvidersManage => "platform.providers.manage",
        TransactionsRead => "platform.transactions.read",
        PricingManage => "platform.pricing.manage",
        AuditRead => "platform.audit.read",
        SystemManage => "platform.system.manage",
        CasesManage => "platform.cases.manage",
    }
}

/// System role keys (seeded in migration 0007).
pub mod roles {
    pub const ORG_OWNER: &str = "org_owner";
    pub const ORG_ADMIN: &str = "org_admin";
    pub const ORG_DEVELOPER: &str = "org_developer";
    pub const ORG_FINANCE: &str = "org_finance";
    pub const ORG_VIEWER: &str = "org_viewer";
    pub const PLATFORM_SUPER_ADMIN: &str = "platform_super_admin";
    pub const PLATFORM_SUPPORT: &str = "platform_support";
}

/// Proof that a user is an active member of an organization, with their permissions.
/// Obtain it only through [`load_membership`] / [`require_org_permission`].
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct MembershipAccess {
    pub organization_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
    pub permissions: BTreeSet<String>,
}

impl MembershipAccess {
    pub fn has(&self, permission: Permission) -> bool {
        self.permissions.contains(permission.as_str())
    }

    pub fn require(&self, permission: Permission) -> Result<()> {
        if self.has(permission) {
            Ok(())
        } else {
            Err(Error::Forbidden)
        }
    }
}

#[derive(sqlx::FromRow)]
struct MembershipRow {
    role_key: String,
    permission_key: Option<String>,
}

/// Loads the caller's membership of an active, non-deleted organization.
pub async fn load_membership(
    pool: &PgPool,
    user_id: Uuid,
    organization_id: Uuid,
) -> Result<Option<MembershipAccess>> {
    let rows = sqlx::query_as::<_, MembershipRow>(
        "SELECT r.key AS role_key, rp.permission_key
           FROM organization_members m
           JOIN organizations o ON o.id = m.organization_id
           JOIN roles r ON r.id = m.role_id
      LEFT JOIN role_permissions rp ON rp.role_id = r.id
          WHERE m.user_id = $1 AND m.organization_id = $2
            AND m.status = 'active' AND o.deleted_at IS NULL AND o.status = 'active'",
    )
    .bind(user_id)
    .bind(organization_id)
    .fetch_all(pool)
    .await?;

    let Some(first) = rows.first() else {
        return Ok(None);
    };
    Ok(Some(MembershipAccess {
        organization_id,
        user_id,
        role: first.role_key.clone(),
        permissions: rows
            .iter()
            .filter_map(|r| r.permission_key.clone())
            .collect(),
    }))
}

/// Authorises `user_id` for `permission` within `organization_id`.
/// Non-members get `NotFound("organization")`; members without two-factor in an
/// organisation that requires it get `MfaRequired`; members lacking the
/// permission get `Forbidden`.
pub async fn require_org_permission(
    pool: &PgPool,
    user_id: Uuid,
    organization_id: Uuid,
    permission: Permission,
) -> Result<MembershipAccess> {
    let access = load_membership(pool, user_id, organization_id)
        .await?
        .ok_or(Error::NotFound("organization"))?;
    // The owner requires two-factor for everyone: set it up first (Account page).
    let blocked: bool = sqlx::query_scalar(
        "SELECT o.mfa_required_at IS NOT NULL AND u.totp_enabled_at IS NULL
           FROM organizations o, users u WHERE o.id = $1 AND u.id = $2",
    )
    .bind(organization_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    if blocked {
        return Err(Error::MfaRequired);
    }
    access.require(permission)?;
    Ok(access)
}

/// Platform roles and permissions held by a user (empty for ordinary users).
#[derive(Debug, Clone, Default, Serialize, utoipa::ToSchema)]
pub struct PlatformAccess {
    pub roles: BTreeSet<String>,
    pub permissions: BTreeSet<String>,
}

impl PlatformAccess {
    pub fn has(&self, permission: PlatformPermission) -> bool {
        self.permissions.contains(permission.as_str())
    }

    pub fn is_staff(&self) -> bool {
        !self.roles.is_empty()
    }
}

pub async fn load_platform_access(pool: &PgPool, user_id: Uuid) -> Result<PlatformAccess> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT r.key, rp.permission_key
           FROM platform_role_assignments a
           JOIN roles r ON r.id = a.role_id
      LEFT JOIN role_permissions rp ON rp.role_id = r.id
          WHERE a.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let mut access = PlatformAccess::default();
    for (role, permission) in rows {
        access.roles.insert(role);
        if let Some(p) = permission {
            access.permissions.insert(p);
        }
    }
    Ok(access)
}

/// Authorises a platform operation. Ordinary users receive `NotFound` so the admin
/// surface is not advertised.
pub async fn require_platform_permission(
    pool: &PgPool,
    user_id: Uuid,
    permission: PlatformPermission,
) -> Result<PlatformAccess> {
    let access = load_platform_access(pool, user_id).await?;
    if !access.is_staff() {
        return Err(Error::NotFound("resource"));
    }
    // Control acts on every organisation's money: staff need two-factor on.
    let mfa: bool =
        sqlx::query_scalar("SELECT totp_enabled_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await?;
    if !mfa {
        return Err(Error::MfaRequired);
    }
    if !access.has(permission) {
        return Err(Error::Forbidden);
    }
    Ok(access)
}

/// Grants a platform role. Used by the bootstrap CLI and by future admin tooling.
pub async fn grant_platform_role(
    pool: &PgPool,
    user_id: Uuid,
    role_key: &str,
    granted_by: Option<Uuid>,
) -> Result<()> {
    let result = sqlx::query(
        "INSERT INTO platform_role_assignments (user_id, role_id, granted_by)
         SELECT $1, id, $3 FROM roles WHERE key = $2 AND scope = 'platform'
         ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(role_key)
    .bind(granted_by)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM roles WHERE key = $1 AND scope = 'platform')",
        )
        .bind(role_key)
        .fetch_one(pool)
        .await?;
        if !exists {
            return Err(Error::validation("role", "isn't a platform role"));
        }
    }
    Ok(())
}

text_enum! {
    /// Platform roles that can be granted to staff.
    pub enum StaffRole {
        SuperAdmin => "platform_super_admin",
        Support => "platform_support",
    }
}

/// A platform staff role assignment.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StaffMember {
    pub user_id: Uuid,
    pub full_name: String,
    pub email: String,
    pub role: String,
    pub granted_at: chrono::DateTime<chrono::Utc>,
    pub granted_by_name: Option<String>,
    /// Phone that gets live alerts by SMS (super admins only).
    pub alert_phone: Option<String>,
}

pub async fn list_staff(pool: &PgPool) -> Result<Vec<StaffMember>> {
    Ok(sqlx::query_as::<_, StaffMember>(
        "SELECT u.id AS user_id, u.full_name, u.email, r.key AS role, a.created_at AS granted_at,
                g.full_name AS granted_by_name, u.alert_phone
           FROM platform_role_assignments a
           JOIN users u ON u.id = a.user_id
           JOIN roles r ON r.id = a.role_id
      LEFT JOIN users g ON g.id = a.granted_by
          ORDER BY a.created_at",
    )
    .fetch_all(pool)
    .await?)
}

/// Removes a platform role. Refuses to remove your own roles or the last super admin.
pub async fn revoke_platform_role(
    pool: &PgPool,
    actor_id: Uuid,
    user_id: Uuid,
    role_key: &str,
) -> Result<()> {
    if actor_id == user_id {
        return Err(Error::PreconditionFailed(
            "you can't remove your own staff role".into(),
        ));
    }
    let mut tx = pool.begin().await?;
    if role_key == roles::PLATFORM_SUPER_ADMIN {
        // Lock the super admin assignments so two concurrent revokes can't both pass.
        let admins: Vec<Uuid> = sqlx::query_scalar(
            "SELECT a.user_id FROM platform_role_assignments a JOIN roles r ON r.id = a.role_id
              WHERE r.key = 'platform_super_admin' FOR UPDATE OF a",
        )
        .fetch_all(&mut *tx)
        .await?;
        if admins.len() <= 1 && admins.contains(&user_id) {
            return Err(Error::PreconditionFailed(
                "Kivanta needs at least one super admin".into(),
            ));
        }
    }
    let removed = sqlx::query(
        "DELETE FROM platform_role_assignments a USING roles r
          WHERE r.id = a.role_id AND a.user_id = $1 AND r.key = $2 AND r.scope = 'platform'",
    )
    .bind(user_id)
    .bind(role_key)
    .execute(&mut *tx)
    .await?;
    if removed.rows_affected() == 0 {
        return Err(Error::NotFound("staff role"));
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membership_require_checks_permission() {
        let access = MembershipAccess {
            organization_id: Uuid::nil(),
            user_id: Uuid::nil(),
            role: roles::ORG_VIEWER.into(),
            permissions: ["projects.read".to_owned()].into_iter().collect(),
        };
        assert!(access.require(Permission::ProjectsRead).is_ok());
        assert!(matches!(
            access.require(Permission::ProjectsManage),
            Err(Error::Forbidden)
        ));
    }

    #[test]
    fn permission_keys_round_trip() {
        for p in Permission::ALL {
            assert_eq!(p.as_str().parse::<Permission>().ok(), Some(*p));
        }
        for p in PlatformPermission::ALL {
            assert!(p.as_str().starts_with("platform."));
        }
    }
}
