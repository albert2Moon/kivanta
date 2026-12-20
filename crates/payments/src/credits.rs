//! Buying SMS and email credit bundles, and sending messages from the dashboard.
//!
//! A bundle is paid with mobile money through the payment engine (source
//! `bundle`). Its credits are added in the same transaction in which the
//! provider confirms that payment, never before.

use chrono::{DateTime, Utc};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use kivanta_notifications::{
    CreditKind,
    credits::{self, Balances, Bundle, Cause, CreditTransaction},
    messages::{self, Message, MessageSource, SendMessageInput, Sender},
};
use kivanta_projects::Environment;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    PaymentStatus,
    engine::{self, CreatePaymentInput, Origin, PaymentSource, Providers},
};

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CreditsOverview {
    pub balances: Balances,
    /// The bundles on sale.
    pub bundles: Vec<Bundle>,
}

pub async fn overview(pool: &PgPool, access: &MembershipAccess) -> Result<CreditsOverview> {
    access.require(Permission::CreditsRead)?;
    let environment = credits::organization_environment(pool, access.organization_id).await?;
    Ok(CreditsOverview {
        balances: credits::balances(pool, access.organization_id, environment).await?,
        bundles: credits::bundles(pool, false).await?,
    })
}

pub async fn history(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<CreditTransaction>> {
    access.require(Permission::CreditsRead)?;
    let environment = credits::organization_environment(pool, access.organization_id).await?;
    credits::transactions(pool, access.organization_id, environment).await
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct BuyBundleInput {
    /// A bundle code from the overview, e.g. `sms_500`.
    pub bundle: String,
    /// The mobile money number that pays.
    pub phone: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CreditPurchase {
    pub id: Uuid,
    pub environment: Environment,
    pub bundle_code: String,
    pub kind: CreditKind,
    pub credits: i32,
    pub amount_minor: i64,
    pub currency: String,
    pub payment_id: Uuid,
    /// The payment's status: credits are added when it is `succeeded`.
    pub payment_status: PaymentStatus,
    /// Why the payment failed, in plain words.
    #[sqlx(try_from = "Option<String>")]
    #[schema(value_type = Option<String>)]
    pub payment_failure_message: crate::engine::FailureMessage,
    /// `awaiting_payment` or `credited`.
    pub status: String,
    pub credited_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

const PURCHASE_COLUMNS: &str = "c.id, c.environment, c.bundle_code, c.kind, c.credits, \
    c.amount_minor, c.currency, c.payment_id, p.status AS payment_status, \
    p.failure_reason AS payment_failure_message, c.status, \
    c.credited_at, c.created_at";

pub async fn buy(
    pool: &PgPool,
    providers: &Providers,
    access: &MembershipAccess,
    idempotency_key: Option<&str>,
    input: BuyBundleInput,
    ctx: &RequestContext,
) -> Result<(CreditPurchase, bool)> {
    access.require(Permission::CreditsManage)?;
    let bundle = credits::bundle(pool, &input.bundle)
        .await?
        .ok_or_else(|| Error::validation("bundle", "choose one of the bundles on sale"))?;
    let environment = credits::organization_environment(pool, access.organization_id).await?;
    let origin = Origin {
        organization_id: access.organization_id,
        environment,
        source: PaymentSource::Bundle,
        project_id: None,
        credential_id: None,
        branch_id: None,
        payment_link_id: None,
        created_by: Some(access.user_id),
    };
    let (payment, created) = engine::create_from(
        pool,
        providers,
        &origin,
        idempotency_key,
        CreatePaymentInput {
            amount_minor: bundle.amount_minor,
            currency: bundle.currency.clone(),
            phone: input.phone,
            description: format!("Kivanta {} credits", bundle.credits),
            provider: None,
        },
    )
    .await?;
    if !created {
        // A replay of the same submission: return the purchase it made.
        let existing: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM credit_purchases WHERE payment_id = $1")
                .bind(payment.id)
                .fetch_optional(pool)
                .await?;
        let id = existing.ok_or_else(|| {
            Error::Conflict("this Idempotency-Key was already used for another payment".into())
        })?;
        return Ok((purchase(pool, access.organization_id, id).await?, false));
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO credit_purchases (id, organization_id, environment, bundle_code, kind,
                                       credits, amount_minor, currency, payment_id, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(access.organization_id)
    .bind(environment)
    .bind(&bundle.code)
    .bind(bundle.kind)
    .bind(bundle.credits)
    .bind(bundle.amount_minor)
    .bind(&bundle.currency)
    .bind(payment.id)
    .bind(access.user_id)
    .execute(pool)
    .await?;
    // The provider may have confirmed before the purchase row existed; the row
    // lock orders this check against the payment's transition.
    let mut tx = pool.begin().await?;
    let status: PaymentStatus =
        sqlx::query_scalar("SELECT status FROM payments WHERE id = $1 FOR UPDATE")
            .bind(payment.id)
            .fetch_one(&mut *tx)
            .await?;
    if status == PaymentStatus::Succeeded {
        grant(&mut tx, payment.id).await?;
    }
    tx.commit().await?;
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(access.user_id, actions::CREDIT_BUNDLE_PURCHASED)
            .organization(access.organization_id)
            .target("credit_purchase", id)
            .context(ctx)
            .metadata(json!({ "bundle": bundle.code, "environment": environment })),
    )
    .await?;
    Ok((purchase(pool, access.organization_id, id).await?, true))
}

async fn purchase(pool: &PgPool, organization_id: Uuid, id: Uuid) -> Result<CreditPurchase> {
    sqlx::query_as(&format!(
        "SELECT {PURCHASE_COLUMNS} FROM credit_purchases c JOIN payments p ON p.id = c.payment_id
          WHERE c.id = $1 AND c.organization_id = $2"
    ))
    .bind(id)
    .bind(organization_id)
    .fetch_optional(pool)
    .await?
    .ok_or(Error::NotFound("credit purchase"))
}

pub async fn get_purchase(
    pool: &PgPool,
    access: &MembershipAccess,
    id: Uuid,
) -> Result<CreditPurchase> {
    access.require(Permission::CreditsRead)?;
    purchase(pool, access.organization_id, id).await
}

pub async fn purchases(pool: &PgPool, access: &MembershipAccess) -> Result<Vec<CreditPurchase>> {
    access.require(Permission::CreditsRead)?;
    Ok(sqlx::query_as(&format!(
        "SELECT {PURCHASE_COLUMNS} FROM credit_purchases c JOIN payments p ON p.id = c.payment_id
          WHERE c.organization_id = $1 ORDER BY c.created_at DESC LIMIT 100"
    ))
    .bind(access.organization_id)
    .fetch_all(pool)
    .await?)
}

/// Adds a purchase's credits once its payment is confirmed. Runs inside the
/// payment's transition; does nothing if already credited (or not yet written:
/// [`buy`] then grants it itself).
pub(crate) async fn grant(conn: &mut PgConnection, payment_id: Uuid) -> Result<()> {
    let row: Option<(Uuid, Uuid, Environment, CreditKind, i32)> = sqlx::query_as(
        "UPDATE credit_purchases SET status = 'credited', credited_at = now()
          WHERE payment_id = $1 AND status = 'awaiting_payment'
        RETURNING id, organization_id, environment, kind, credits",
    )
    .bind(payment_id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some((id, organization_id, environment, kind, amount)) = row {
        credits::apply(
            conn,
            organization_id,
            environment,
            kind,
            amount,
            Cause::Purchase(id),
            credits::Pool::Organization,
        )
        .await?;
        tracing::info!(purchase_id = %id, credits = amount, "credit bundle credited");
    }
    Ok(())
}

// ---- Messages and settings ---------------------------------------------------

pub async fn send_message(
    pool: &PgPool,
    access: &MembershipAccess,
    input: SendMessageInput,
    ctx: &RequestContext,
) -> Result<Message> {
    access.require(Permission::NotificationsManage)?;
    let environment = credits::organization_environment(pool, access.organization_id).await?;
    let sender = Sender {
        organization_id: access.organization_id,
        environment,
        source: MessageSource::Dashboard,
        project_id: None,
        created_by: Some(access.user_id),
        payment_id: None,
    };
    let mut tx = pool.begin().await?;
    let row = messages::queue(&mut tx, &sender, &input).await?;
    tx.commit().await?;
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(access.user_id, actions::MESSAGE_SENT)
            .organization(access.organization_id)
            .target("message", row.id)
            .context(ctx)
            .metadata(json!({ "channel": row.channel, "credits": row.credits })),
    )
    .await?;
    Ok(row.view())
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NotificationSettings {
    /// Text the payer a receipt when a dashboard, link or QR payment succeeds.
    /// Each receipt uses one SMS credit.
    pub sms_receipts: bool,
    /// Remind customers about open invoices 3 days before the due date, on
    /// it, and 3 days after. Each reminder uses credits.
    #[serde(default)]
    pub invoice_reminders: bool,
    /// Template for reminders; used when its channel matches the customer's
    /// contact (SMS when the invoice has a phone number, else email).
    #[serde(default)]
    pub invoice_reminder_template_id: Option<Uuid>,
}

pub async fn settings(pool: &PgPool, access: &MembershipAccess) -> Result<NotificationSettings> {
    access.require(Permission::NotificationsRead)?;
    let row: Option<(bool, bool, Option<Uuid>)> = sqlx::query_as(
        "SELECT s.sms_receipts, s.invoice_reminders,
                (SELECT t.id FROM message_templates t
                  WHERE t.id = s.invoice_reminder_template_id AND t.deleted_at IS NULL)
           FROM notification_settings s WHERE s.organization_id = $1",
    )
    .bind(access.organization_id)
    .fetch_optional(pool)
    .await?;
    let (sms_receipts, invoice_reminders, invoice_reminder_template_id) =
        row.unwrap_or((false, false, None));
    Ok(NotificationSettings {
        sms_receipts,
        invoice_reminders,
        invoice_reminder_template_id,
    })
}

pub async fn update_settings(
    pool: &PgPool,
    access: &MembershipAccess,
    input: NotificationSettings,
    ctx: &RequestContext,
) -> Result<NotificationSettings> {
    access.require(Permission::NotificationsManage)?;
    if let Some(id) = input.invoice_reminder_template_id {
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM message_templates
              WHERE id = $1 AND (organization_id = $2 OR organization_id IS NULL)
                AND deleted_at IS NULL)",
        )
        .bind(id)
        .bind(access.organization_id)
        .fetch_one(pool)
        .await?;
        if !ok {
            return Err(Error::validation(
                "invoice_reminder_template_id",
                "is not one of this organisation's templates",
            ));
        }
    }
    sqlx::query(
        "INSERT INTO notification_settings
                (organization_id, sms_receipts, invoice_reminders, invoice_reminder_template_id)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (organization_id) DO UPDATE
            SET sms_receipts = $2, invoice_reminders = $3, invoice_reminder_template_id = $4,
                updated_at = now()",
    )
    .bind(access.organization_id)
    .bind(input.sms_receipts)
    .bind(input.invoice_reminders)
    .bind(input.invoice_reminder_template_id)
    .execute(pool)
    .await?;
    kivanta_audit::record(
        pool,
        &AuditEvent::by_user(access.user_id, actions::NOTIFICATION_SETTINGS_UPDATED)
            .organization(access.organization_id)
            .target("organization", access.organization_id)
            .context(ctx)
            .metadata(json!({
                "sms_receipts": input.sms_receipts,
                "invoice_reminders": input.invoice_reminders,
                "invoice_reminder_template_id": input.invoice_reminder_template_id,
            })),
    )
    .await?;
    Ok(input)
}
