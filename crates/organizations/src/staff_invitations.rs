//! Invitations to join Kivanta staff (Control).
//!
//! A super admin enters an email and a role. The worker emails a one-time link
//! (a fresh token on every send, so resending invalidates the old link), valid
//! for 7 days. The invitee either creates their account from the link (their
//! own name and password) or, if they already have one, signs in and accepts.
//! Either way they get the role, and Control then asks them to turn on
//! two-factor sign-in before anything else.

use chrono::{DateTime, Utc};
use kivanta_access::StaffRole;
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result,
    error::is_unique_violation,
    validation::{is_valid_email, normalize_email},
};
use kivanta_identity::{RegisterInput, User, token, users};
use kivanta_outbox::{NewEvent, topics};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::invitations::InvitationState;

const VALID_DAYS: i32 = 7;

const STATE_SQL: &str =
    "CASE WHEN i.status = 'pending' AND i.expires_at <= now() THEN 'expired' ELSE i.status END";

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StaffInvitation {
    pub id: Uuid,
    pub email: String,
    pub role: StaffRole,
    pub state: InvitationState,
    pub invited_by_name: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    /// Null until the worker has sent the email.
    pub sent_at: Option<DateTime<Utc>>,
}

fn select() -> String {
    format!(
        "SELECT i.id, i.email, i.role_key AS role, {STATE_SQL} AS state,
                u.full_name AS invited_by_name, i.created_at, i.expires_at, i.sent_at
           FROM staff_invitations i JOIN users u ON u.id = i.invited_by"
    )
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct InviteStaffInput {
    pub email: String,
    pub role: StaffRole,
}

async fn request_send(conn: &mut PgConnection, id: Uuid) -> Result<()> {
    kivanta_outbox::enqueue(
        conn,
        NewEvent {
            topic: topics::STAFF_INVITATION_SEND_REQUESTED,
            aggregate_type: "staff_invitation",
            aggregate_id: id,
            organization_id: None,
            payload: json!({ "invitation_id": id }),
        },
    )
    .await?;
    Ok(())
}

async fn fetch(conn: &mut PgConnection, id: Uuid) -> Result<StaffInvitation> {
    Ok(
        sqlx::query_as::<_, StaffInvitation>(&format!("{} WHERE i.id = $1", select()))
            .bind(id)
            .fetch_one(&mut *conn)
            .await?,
    )
}

/// Invites someone to Kivanta staff. Callers check the staff permission.
pub async fn create(
    pool: &PgPool,
    staff_id: Uuid,
    input: InviteStaffInput,
    ctx: &RequestContext,
) -> Result<StaffInvitation> {
    let email = normalize_email(&input.email);
    if !is_valid_email(&email) {
        return Err(Error::validation("email", "must be a valid email address"));
    }
    let already: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM platform_role_assignments a
                          JOIN users u ON u.id = a.user_id JOIN roles r ON r.id = a.role_id
                         WHERE u.email = $1 AND r.key = $2)",
    )
    .bind(&email)
    .bind(input.role)
    .fetch_one(pool)
    .await?;
    if already {
        return Err(Error::Conflict("this person already has that role".into()));
    }
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE staff_invitations SET status = 'revoked', revoked_at = now(), revoked_by = $2
          WHERE email = $1 AND status = 'pending' AND expires_at <= now()",
    )
    .bind(&email)
    .bind(staff_id)
    .execute(&mut *tx)
    .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO staff_invitations (id, email, role_key, invited_by, expires_at)
         VALUES ($1, $2, $3, $4, now() + make_interval(days => $5)) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(&email)
    .bind(input.role)
    .bind(staff_id)
    .bind(VALID_DAYS)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| {
        if is_unique_violation(&e, Some("staff_invitations_one_pending")) {
            Error::Conflict(
                "this address already has a pending invitation; resend it instead".into(),
            )
        } else {
            e.into()
        }
    })?;
    request_send(&mut tx, id).await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::STAFF_INVITED)
            .target("staff_invitation", id)
            .context(ctx)
            .metadata(json!({ "role": input.role })),
    )
    .await?;
    let invitation = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(invitation)
}

/// Pending and expired invitations.
pub async fn list(pool: &PgPool) -> Result<Vec<StaffInvitation>> {
    Ok(sqlx::query_as::<_, StaffInvitation>(&format!(
        "{} WHERE i.status = 'pending' ORDER BY i.created_at DESC",
        select()
    ))
    .fetch_all(pool)
    .await?)
}

/// Sends again with a new link, valid for another 7 days.
pub async fn resend(
    pool: &PgPool,
    staff_id: Uuid,
    id: Uuid,
    ctx: &RequestContext,
) -> Result<StaffInvitation> {
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE staff_invitations SET expires_at = now() + make_interval(days => $2)
          WHERE id = $1 AND status = 'pending'",
    )
    .bind(id)
    .bind(VALID_DAYS)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("invitation"));
    }
    request_send(&mut tx, id).await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::STAFF_INVITATION_RESENT)
            .target("staff_invitation", id)
            .context(ctx),
    )
    .await?;
    let invitation = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(invitation)
}

pub async fn revoke(pool: &PgPool, staff_id: Uuid, id: Uuid, ctx: &RequestContext) -> Result<()> {
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE staff_invitations SET status = 'revoked', revoked_at = now(), revoked_by = $2
          WHERE id = $1 AND status = 'pending'",
    )
    .bind(id)
    .bind(staff_id)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("invitation"));
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::STAFF_INVITATION_REVOKED)
            .target("staff_invitation", id)
            .context(ctx),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// What the worker needs to send the email.
#[derive(Debug, Clone)]
pub struct StaffInvitationEmail {
    pub token: String,
    pub email: String,
    pub inviter_name: String,
    pub role: StaffRole,
    pub expires_at: DateTime<Utc>,
}

/// Sets a fresh token (replacing any earlier link). `None` when nothing to send.
pub async fn prepare_email(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<StaffInvitationEmail>> {
    let token = token::generate("");
    let row: Option<(String, String, StaffRole, DateTime<Utc>)> = sqlx::query_as(
        "WITH updated AS (
            UPDATE staff_invitations SET token_hash = $2, sent_at = now()
             WHERE id = $1 AND status = 'pending' AND expires_at > now()
            RETURNING email, invited_by, role_key, expires_at)
         SELECT x.email, u.full_name, x.role_key, x.expires_at
           FROM updated x JOIN users u ON u.id = x.invited_by",
    )
    .bind(id)
    .bind(token::hash(&token))
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(
        |(email, inviter_name, role, expires_at)| StaffInvitationEmail {
            token,
            email,
            inviter_name,
            role,
            expires_at,
        },
    ))
}

/// What the invitee sees before joining.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StaffInvitationPreview {
    pub email: String,
    pub role: StaffRole,
    pub invited_by_name: String,
    pub state: InvitationState,
    pub expires_at: DateTime<Utc>,
    /// The address already has a Kivanta account: sign in and accept, rather
    /// than create one.
    pub account_exists: bool,
}

pub async fn preview(pool: &PgPool, presented: &str) -> Result<StaffInvitationPreview> {
    sqlx::query_as::<_, StaffInvitationPreview>(&format!(
        "SELECT i.email, i.role_key AS role, u.full_name AS invited_by_name, {STATE_SQL} AS state,
                i.expires_at, EXISTS (SELECT 1 FROM users x WHERE x.email = i.email) AS account_exists
           FROM staff_invitations i JOIN users u ON u.id = i.invited_by
          WHERE i.token_hash = $1"
    ))
    .bind(token::hash(presented.trim()))
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("invitation"))
}

/// Locks a pending invitation by token: `(id, email, role, invited_by)`.
async fn lock_pending(
    conn: &mut PgConnection,
    presented: &str,
) -> Result<(Uuid, String, StaffRole, Uuid)> {
    let row: Option<(Uuid, String, StaffRole, Uuid, InvitationState)> = sqlx::query_as(&format!(
        "SELECT i.id, i.email, i.role_key, i.invited_by, {STATE_SQL}
           FROM staff_invitations i WHERE i.token_hash = $1 FOR UPDATE"
    ))
    .bind(token::hash(presented.trim()))
    .fetch_optional(&mut *conn)
    .await?;
    let (id, email, role, invited_by, state) = row.ok_or(Error::NotFound("invitation"))?;
    if state != InvitationState::Pending {
        return Err(Error::PreconditionFailed(
            "this invitation is no longer valid; ask for a new one".into(),
        ));
    }
    Ok((id, email, role, invited_by))
}

/// Grants the role and closes the invitation, in the caller's transaction.
async fn join(
    conn: &mut PgConnection,
    id: Uuid,
    user_id: Uuid,
    role: StaffRole,
    invited_by: Uuid,
    ctx: &RequestContext,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO platform_role_assignments (user_id, role_id, granted_by)
         SELECT $1, id, $3 FROM roles WHERE key = $2 AND scope = 'platform'
         ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(role)
    .bind(invited_by)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE staff_invitations SET status = 'accepted', accepted_at = now(), accepted_by = $2 WHERE id = $1",
    )
    .bind(id)
    .bind(user_id)
    .execute(&mut *conn)
    .await?;
    // The link came to this inbox, so the address is confirmed.
    sqlx::query(
        "UPDATE users SET email_verified_at = coalesce(email_verified_at, now()) WHERE id = $1",
    )
    .bind(user_id)
    .execute(&mut *conn)
    .await?;
    kivanta_audit::record(
        &mut *conn,
        &AuditEvent::by_user(user_id, actions::STAFF_JOINED)
            .target("staff_invitation", id)
            .context(ctx)
            .metadata(json!({ "role": role })),
    )
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct JoinStaffInput {
    pub token: String,
    pub full_name: String,
    #[schema(format = Password, min_length = 12)]
    pub password: String,
}

/// Creates the invitee's account from the link and gives them the role.
/// The caller signs them in.
pub async fn join_new(pool: &PgPool, input: JoinStaffInput, ctx: &RequestContext) -> Result<User> {
    let email: String = {
        let mut conn = pool.acquire().await?;
        let (_, email, _, _) = lock_pending(&mut conn, &input.token).await?;
        email
    };
    // Fails with a conflict if the address already has an account.
    let user = users::register(
        pool,
        RegisterInput {
            email,
            full_name: input.full_name,
            password: input.password,
        },
        ctx,
    )
    .await?;
    let mut tx = pool.begin().await?;
    let (id, _, role, invited_by) = lock_pending(&mut tx, &input.token).await?;
    join(&mut tx, id, user.id, role, invited_by, ctx).await?;
    tx.commit().await?;
    Ok(users::find_by_id(pool, user.id).await?.unwrap_or(user))
}

/// Accepts the invitation for a signed-in user, whose email must match.
pub async fn accept(
    pool: &PgPool,
    user: &User,
    presented: &str,
    ctx: &RequestContext,
) -> Result<()> {
    let mut tx = pool.begin().await?;
    let (id, email, role, invited_by) = lock_pending(&mut tx, presented).await?;
    if email != user.email {
        return Err(Error::PreconditionFailed(
            "this invitation was sent to a different email address; sign in with that address to accept it".into(),
        ));
    }
    join(&mut tx, id, user.id, role, invited_by, ctx).await?;
    tx.commit().await?;
    Ok(())
}
