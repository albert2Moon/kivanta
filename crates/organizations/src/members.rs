//! Changing members' roles and removing members.
//!
//! Guards: the owner's membership cannot be changed or removed here, nobody can
//! change or remove their own membership, and the owner role cannot be granted.

use kivanta_access::{MembershipAccess, Permission, roles};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

text_enum! {
    /// Roles that can be given to members by invitation or role change. The owner
    /// role is deliberately absent.
    pub enum AssignableRole {
        Admin => "org_admin",
        Developer => "org_developer",
        Finance => "org_finance",
        Viewer => "org_viewer",
    }
}

impl AssignableRole {
    pub const fn label(self) -> &'static str {
        match self {
            AssignableRole::Admin => "Admin",
            AssignableRole::Developer => "Developer",
            AssignableRole::Finance => "Finance",
            AssignableRole::Viewer => "Viewer",
        }
    }
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct ChangeRoleInput {
    pub role: AssignableRole,
}

/// Loads the target's current role, refusing changes to oneself or the owner.
async fn guard_target(pool: &PgPool, access: &MembershipAccess, user_id: Uuid) -> Result<()> {
    access.require(Permission::MembersManage)?;
    if user_id == access.user_id {
        return Err(Error::PreconditionFailed(
            "you can't change or remove your own membership".into(),
        ));
    }
    let role: Option<String> = sqlx::query_scalar(
        "SELECT r.key FROM organization_members m JOIN roles r ON r.id = m.role_id
          WHERE m.organization_id = $1 AND m.user_id = $2 AND m.status = 'active'",
    )
    .bind(access.organization_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    match role.as_deref() {
        None => Err(Error::NotFound("member")),
        Some(roles::ORG_OWNER) => Err(Error::PreconditionFailed(
            "the owner's membership can't be changed".into(),
        )),
        Some(_) => Ok(()),
    }
}

pub async fn change_role(
    pool: &PgPool,
    access: &MembershipAccess,
    user_id: Uuid,
    input: ChangeRoleInput,
    ctx: &RequestContext,
) -> Result<()> {
    guard_target(pool, access, user_id).await?;
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE organization_members SET role_id = (SELECT id FROM roles WHERE key = $3 AND scope = 'organization')
          WHERE organization_id = $1 AND user_id = $2",
    )
    .bind(access.organization_id)
    .bind(user_id)
    .bind(input.role)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::MEMBER_ROLE_CHANGED)
            .organization(access.organization_id)
            .target("user", user_id)
            .context(ctx)
            .metadata(json!({ "role": input.role })),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Removes a member. Their access ends immediately: every permission check requires
/// an active membership.
pub async fn remove(
    pool: &PgPool,
    access: &MembershipAccess,
    user_id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    guard_target(pool, access, user_id).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE organization_members SET status = 'removed' WHERE organization_id = $1 AND user_id = $2")
        .bind(access.organization_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::MEMBER_REMOVED)
            .organization(access.organization_id)
            .target("user", user_id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
