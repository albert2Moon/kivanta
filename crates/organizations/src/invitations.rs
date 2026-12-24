//! Invitations to join an organization.
//!
//! Lifecycle: `pending` → `accepted` or `revoked`; a pending invitation past
//! `expires_at` is reported as `expired`. The invitation email is sent by the
//! worker, which sets a fresh token hash each time it sends, so resending
//! invalidates the previous link.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result,
    error::is_unique_violation,
    text_enum,
    validation::{is_valid_email, normalize_email},
};
use kivanta_identity::{User, token};
use kivanta_outbox::{NewEvent, topics};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{OrganizationKind, members::AssignableRole};

/// Invitations stay valid for 7 days from when they were last sent.
const VALID_DAYS: i32 = 7;

text_enum! {
    pub enum InvitationState {
        Pending => "pending",
        Accepted => "accepted",
        Revoked => "revoked",
        Expired => "expired",
    }
}

/// SQL expression deriving the reported state (expiry is time-based).
const STATE_SQL: &str =
    "CASE WHEN i.status = 'pending' AND i.expires_at <= now() THEN 'expired' ELSE i.status END";

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Invitation {
    pub id: Uuid,
    pub email: String,
    pub role: AssignableRole,
    pub state: InvitationState,
    pub invited_by_name: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    /// Null until the worker has sent the email.
    pub sent_at: Option<DateTime<Utc>>,
}

fn invitation_select() -> String {
    format!(
        "SELECT i.id, i.email, r.key AS role, {STATE_SQL} AS state, u.full_name AS invited_by_name,
                i.created_at, i.expires_at, i.sent_at
           FROM organization_invitations i
           JOIN roles r ON r.id = i.role_id
           JOIN users u ON u.id = i.invited_by"
    )
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CreateInvitationInput {
    pub email: String,
    pub role: AssignableRole,
}

pub async fn create(
    pool: &PgPool,
    access: &MembershipAccess,
    input: CreateInvitationInput,
    ctx: &RequestContext,
) -> Result<Invitation> {
    access.require(Permission::MembersManage)?;
    let email = normalize_email(&input.email);
    if !is_valid_email(&email) {
        return Err(Error::validation("email", "must be a valid email address"));
    }
    let already_member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM organization_members m JOIN users u ON u.id = m.user_id
                         WHERE m.organization_id = $1 AND u.email = $2 AND m.status = 'active')",
    )
    .bind(access.organization_id)
    .bind(&email)
    .fetch_one(pool)
    .await?;
    if already_member {
        return Err(Error::Conflict("this person is already a member".into()));
    }

    let mut tx = pool.begin().await?;
    // An expired pending invitation for the same address is closed off first.
    sqlx::query(
        "UPDATE organization_invitations SET status = 'revoked', revoked_at = now(), revoked_by = $3
          WHERE organization_id = $1 AND email = $2 AND status = 'pending' AND expires_at <= now()",
    )
    .bind(access.organization_id)
    .bind(&email)
    .bind(access.user_id)
    .execute(&mut *tx)
    .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO organization_invitations (id, organization_id, email, role_id, invited_by, expires_at)
         SELECT $1, $2, $3, r.id, $4, now() + make_interval(days => $6)
           FROM roles r WHERE r.key = $5 AND r.scope = 'organization'
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(access.organization_id)
    .bind(&email)
    .bind(access.user_id)
    .bind(input.role)
    .bind(VALID_DAYS)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| {
        if is_unique_violation(&e, Some("organization_invitations_one_pending")) {
            Error::Conflict("this address already has a pending invitation; resend it instead".into())
        } else {
            e.into()
        }
    })?;
    request_send(&mut tx, access, id).await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::MEMBER_INVITED)
            .organization(access.organization_id)
            .target("invitation", id)
            .context(ctx)
            .metadata(json!({ "role": input.role })),
    )
    .await?;
    let invitation =
        sqlx::query_as::<_, Invitation>(&format!("{} WHERE i.id = $1", invitation_select()))
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(invitation)
}

async fn request_send(conn: &mut PgConnection, access: &MembershipAccess, id: Uuid) -> Result<()> {
    kivanta_outbox::enqueue(
        conn,
        NewEvent {
            topic: topics::INVITATION_SEND_REQUESTED,
            aggregate_type: "invitation",
            aggregate_id: id,
            organization_id: Some(access.organization_id),
            payload: json!({ "invitation_id": id }),
        },
    )
    .await?;
    Ok(())
}

/// Pending and expired invitations (accepted and revoked ones are history in the audit log).
pub async fn list(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<Invitation>> {
    access.require(Permission::MembersRead)?;
    Ok(sqlx::query_as::<_, Invitation>(&format!(
        "{} WHERE i.organization_id = $1 AND i.status = 'pending' ORDER BY i.created_at DESC",
        invitation_select()
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?)
}

/// Sends the invitation again with a new link, valid for another 7 days.
pub async fn resend(
    pool: &PgPool,
    access: &MembershipAccess,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<Invitation> {
    access.require(Permission::MembersManage)?;
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE organization_invitations SET expires_at = now() + make_interval(days => $3)
          WHERE id = $1 AND organization_id = $2 AND status = 'pending'",
    )
    .bind(id)
    .bind(access.organization_id)
    .bind(VALID_DAYS)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("invitation"));
    }
    request_send(&mut tx, access, id).await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::MEMBER_INVITATION_RESENT)
            .organization(access.organization_id)
            .target("invitation", id)
            .context(ctx),
    )
    .await?;
    let invitation =
        sqlx::query_as::<_, Invitation>(&format!("{} WHERE i.id = $1", invitation_select()))
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(invitation)
}

pub async fn revoke(
    pool: &PgPool,
    access: &MembershipAccess,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    access.require(Permission::MembersManage)?;
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE organization_invitations SET status = 'revoked', revoked_at = now(), revoked_by = $3
          WHERE id = $1 AND organization_id = $2 AND status = 'pending'",
    )
    .bind(id)
    .bind(access.organization_id)
    .bind(access.user_id)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("invitation"));
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::MEMBER_INVITATION_REVOKED)
            .organization(access.organization_id)
            .target("invitation", id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// What the worker needs to send an invitation email.
#[derive(Debug, Clone)]
pub struct InvitationEmail {
    pub token: String,
    pub email: String,
    pub organization_name: String,
    pub inviter_name: String,
    pub role: AssignableRole,
    pub expires_at: DateTime<Utc>,
}

/// Sets a fresh token for a pending, unexpired invitation (replacing any earlier
/// link) and returns the email details. `None` when there is nothing to send.
pub async fn prepare_email(
    conn: &mut PgConnection,
    invitation_id: Uuid,
) -> Result<Option<InvitationEmail>> {
    let token = token::generate("");
    let row: Option<(String, String, String, AssignableRole, DateTime<Utc>)> = sqlx::query_as(
        "WITH updated AS (
            UPDATE organization_invitations SET token_hash = $2, sent_at = now()
             WHERE id = $1 AND status = 'pending' AND expires_at > now()
            RETURNING email, organization_id, invited_by, role_id, expires_at)
         SELECT u.email, o.name, inviter.full_name, r.key, u.expires_at
           FROM updated u
           JOIN organizations o ON o.id = u.organization_id
           JOIN users inviter ON inviter.id = u.invited_by
           JOIN roles r ON r.id = u.role_id",
    )
    .bind(invitation_id)
    .bind(token::hash(&token))
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(
        |(email, organization_name, inviter_name, role, expires_at)| InvitationEmail {
            token,
            email,
            organization_name,
            inviter_name,
            role,
            expires_at,
        },
    ))
}

/// What the invitee sees before accepting.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InvitationPreview {
    pub organization_name: String,
    pub organization_kind: OrganizationKind,
    pub email: String,
    pub role: AssignableRole,
    pub invited_by_name: String,
    pub state: InvitationState,
    pub expires_at: DateTime<Utc>,
}

/// Looks up an invitation by its link token. Unknown tokens are `NotFound`.
pub async fn preview(pool: &PgPool, presented: &str) -> Result<InvitationPreview> {
    sqlx::query_as::<_, InvitationPreview>(&format!(
        "SELECT o.name AS organization_name, o.kind AS organization_kind, i.email, r.key AS role,
                u.full_name AS invited_by_name, {STATE_SQL} AS state, i.expires_at
           FROM organization_invitations i
           JOIN organizations o ON o.id = i.organization_id
           JOIN roles r ON r.id = i.role_id
           JOIN users u ON u.id = i.invited_by
          WHERE i.token_hash = $1"
    ))
    .bind(token::hash(presented.trim()))
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("invitation"))
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AcceptedInvitation {
    pub organization_id: Uuid,
    pub organization_kind: OrganizationKind,
}

/// Accepts an invitation for the signed-in user, whose email must match.
/// Accepting proves control of the inbox, so the email is marked confirmed.
pub async fn accept(
    pool: &PgPool,
    user: &User,
    presented: &str,
    ctx: &RequestContext,
) -> Result<AcceptedInvitation> {
    let mut tx = pool.begin().await?;
    let invitation: Option<(Uuid, Uuid, String, Uuid, InvitationState, OrganizationKind)> =
        sqlx::query_as(&format!(
            "SELECT i.id, i.organization_id, i.email, i.role_id, {STATE_SQL}, o.kind
           FROM organization_invitations i JOIN organizations o ON o.id = i.organization_id
          WHERE i.token_hash = $1 AND o.deleted_at IS NULL AND o.status = 'active'
          FOR UPDATE OF i"
        ))
        .bind(token::hash(presented.trim()))
        .fetch_optional(&mut *tx)
        .await?;
    let (id, organization_id, email, role_id, state, kind) =
        invitation.ok_or(Error::NotFound("invitation"))?;
    if state != InvitationState::Pending {
        return Err(Error::PreconditionFailed(
            "this invitation is no longer valid; ask for a new one".into(),
        ));
    }
    if email != user.email {
        return Err(Error::PreconditionFailed(
            "this invitation was sent to a different email address; sign in with that address to accept it".into(),
        ));
    }

    // Re-activates a previously removed member; an active member is a conflict.
    let joined = sqlx::query(
        "INSERT INTO organization_members (organization_id, user_id, role_id, invited_by)
         SELECT $1, $2, $3, invited_by FROM organization_invitations WHERE id = $4
         ON CONFLICT (organization_id, user_id) DO UPDATE
            SET role_id = EXCLUDED.role_id, status = 'active', invited_by = EXCLUDED.invited_by
          WHERE organization_members.status <> 'active'",
    )
    .bind(organization_id)
    .bind(user.id)
    .bind(role_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if joined.rows_affected() == 0 {
        return Err(Error::Conflict(
            "you're already a member of this organization".into(),
        ));
    }
    sqlx::query("UPDATE organization_invitations SET status = 'accepted', accepted_at = now(), accepted_by = $2 WHERE id = $1")
        .bind(id)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE users SET email_verified_at = coalesce(email_verified_at, now()) WHERE id = $1",
    )
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user.id, actions::MEMBER_JOINED)
            .organization(organization_id)
            .target("invitation", id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(AcceptedInvitation {
        organization_id,
        organization_kind: kind,
    })
}

/// Worker maintenance: drops the link hashes of organisation and staff
/// invitations that expired more than a day ago or were accepted or revoked.
/// The rows stay, so owners still see them as expired.
pub async fn clear_stale_tokens(pool: &PgPool) -> Result<u64> {
    let mut cleared = 0;
    for table in ["organization_invitations", "staff_invitations"] {
        cleared += sqlx::query(&format!(
            "UPDATE {table} SET token_hash = NULL
              WHERE token_hash IS NOT NULL
                AND (status <> 'pending' OR expires_at < now() - interval '1 day')"
        ))
        .execute(pool)
        .await?
        .rows_affected();
    }
    Ok(cleared)
}
