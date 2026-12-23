//! Email preferences for routine emails: payout results, refund approval
//! requests and Control work assignments. Everything else (security alerts,
//! sign-in, invitations, billing) is always sent.
//!
//! No stored row means on. Each person sees only the kinds that apply to
//! them, and the worker leaves out anyone who turned a kind off, using
//! [`email_allowed_sql`] in its recipient queries.

use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result, text_enum};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

text_enum! {
    pub enum NotificationCategory {
        PayoutResults => "payout_results",
        RefundApprovals => "refund_approvals",
        WorkAssignments => "work_assignments",
    }
}

/// SQL condition that is true unless user `user_column` turned `category`
/// emails off, e.g. `email_allowed_sql("u.id", NotificationCategory::PayoutResults)`.
pub fn email_allowed_sql(user_column: &str, category: NotificationCategory) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM user_notification_preferences np
                      WHERE np.user_id = {user_column} AND np.category = '{}' AND NOT np.email)",
        category.as_str()
    )
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct NotificationPreference {
    pub category: NotificationCategory,
    pub email: bool,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct NotificationPreferenceInput {
    pub category: NotificationCategory,
    pub email: bool,
}

/// The kinds that apply to this person: payout results for organisation
/// owners, refund approvals for people who can approve refunds, work
/// assignments for staff.
async fn applicable(pool: &PgPool, user_id: Uuid) -> Result<Vec<NotificationCategory>> {
    let (owner, approver, staff): (bool, bool, bool) = sqlx::query_as(
        "SELECT
            EXISTS (SELECT 1 FROM organization_members m JOIN roles r ON r.id = m.role_id
                     WHERE m.user_id = $1 AND m.status = 'active' AND r.key = 'org_owner'),
            EXISTS (SELECT 1 FROM organization_members m
                      JOIN role_permissions rp ON rp.role_id = m.role_id
                     WHERE m.user_id = $1 AND m.status = 'active'
                       AND rp.permission_key = 'refunds.manage'),
            EXISTS (SELECT 1 FROM platform_role_assignments WHERE user_id = $1)",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    let mut out = Vec::new();
    if owner {
        out.push(NotificationCategory::PayoutResults);
    }
    if approver {
        out.push(NotificationCategory::RefundApprovals);
    }
    if staff {
        out.push(NotificationCategory::WorkAssignments);
    }
    Ok(out)
}

pub async fn list(pool: &PgPool, user_id: Uuid) -> Result<Vec<NotificationPreference>> {
    let off: Vec<NotificationCategory> = sqlx::query_scalar(
        "SELECT category FROM user_notification_preferences WHERE user_id = $1 AND NOT email",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(applicable(pool, user_id)
        .await?
        .into_iter()
        .map(|category| NotificationPreference {
            category,
            email: !off.contains(&category),
        })
        .collect())
}

pub async fn set(
    pool: &PgPool,
    user_id: Uuid,
    input: NotificationPreferenceInput,
    ctx: &RequestContext,
) -> Result<Vec<NotificationPreference>> {
    if !applicable(pool, user_id).await?.contains(&input.category) {
        return Err(Error::validation(
            "category",
            "doesn't apply to your account",
        ));
    }
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO user_notification_preferences (user_id, category, email)
         VALUES ($1, $2, $3)
         ON CONFLICT (user_id, category) DO UPDATE SET email = EXCLUDED.email, updated_at = now()",
    )
    .bind(user_id)
    .bind(input.category)
    .bind(input.email)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::USER_NOTIFICATIONS_UPDATED)
            .target("user", user_id)
            .context(ctx)
            .metadata(json!({ "category": input.category, "email": input.email })),
    )
    .await?;
    tx.commit().await?;
    list(pool, user_id).await
}
