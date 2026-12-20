//! Control: an organisation's plan, Enterprise overrides, add-ons and holding
//! period. Every change is audited. Authorisation is the caller's (platform
//! roles only).

use std::collections::BTreeMap;

use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{Error, RequestContext, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    billing,
    plan_limits::{self, Effective, Feature, Limit, Overrides, PlanConfig, Usage},
    settlement::{self, HoldStatus},
};

const FEATURES: [Feature; 4] = [
    Feature::CustomMessageTemplates,
    Feature::AutoInvoiceReminders,
    Feature::PayoutOnRequest,
    Feature::FreeDailyPayout,
];

/// Everything Control shows about an organisation's plan.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct OrganizationPlan {
    pub effective: Effective,
    /// What staff have changed, if anything.
    pub overrides: Option<Overrides>,
    pub usage: Vec<Usage>,
    pub hold: HoldStatus,
    /// Every plan, staff-only ones included.
    pub plans: Vec<PlanConfig>,
    pub addons: Vec<plan_limits::AddonConfig>,
    /// The limit and feature keys an override can set.
    pub limit_keys: Vec<String>,
    pub feature_keys: Vec<String>,
}

async fn ensure_organization(conn: &mut sqlx::PgConnection, organization_id: Uuid) -> Result<()> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM organizations WHERE id = $1 AND deleted_at IS NULL)",
    )
    .bind(organization_id)
    .fetch_one(&mut *conn)
    .await?;
    if exists {
        Ok(())
    } else {
        Err(Error::NotFound("organization"))
    }
}

pub async fn organization_plan(pool: &PgPool, organization_id: Uuid) -> Result<OrganizationPlan> {
    let mut conn = pool.acquire().await?;
    ensure_organization(&mut conn, organization_id).await?;
    let overrides: Option<Overrides> = sqlx::query_as(
        "SELECT monthly_amount_minor, annual_amount_minor, collection_fee_bps::bigint AS collection_fee_bps, limits, features
           FROM organization_plan_overrides WHERE organization_id = $1",
    )
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?;
    let config = plan_limits::config();
    Ok(OrganizationPlan {
        effective: plan_limits::effective(&mut conn, organization_id).await?,
        overrides,
        usage: plan_limits::usage(&mut conn, organization_id).await?,
        hold: settlement::hold_status(&mut conn, organization_id).await?,
        plans: config.plans.clone(),
        addons: config.addons.clone(),
        limit_keys: Limit::ALL.iter().map(|l| l.key().to_owned()).collect(),
        feature_keys: FEATURES.iter().map(|f| f.key().to_owned()).collect(),
    })
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct StaffPlanInput {
    /// Any plan, staff-only ones (Enterprise) included.
    pub plan_code: String,
}

/// Moves an organisation to a plan, by the same rules as the business itself:
/// dearer at once with proration, cheaper from the 1st of next month.
pub async fn change_plan(
    pool: &PgPool,
    staff_id: Uuid,
    organization_id: Uuid,
    input: StaffPlanInput,
    ctx: &RequestContext,
) -> Result<()> {
    let plan = billing::plan(&input.plan_code)
        .ok_or_else(|| Error::validation("plan_code", "no such plan"))?;
    let mut tx = pool.begin().await?;
    ensure_organization(&mut tx, organization_id).await?;
    billing::change_plan(
        &mut tx,
        organization_id,
        plan,
        Some((staff_id, ctx)),
        billing::kampala_today(),
        false,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct OverridesInput {
    pub monthly_amount_minor: Option<i64>,
    pub annual_amount_minor: Option<i64>,
    pub collection_fee_bps: Option<i64>,
    /// Limit key → value (`null` = unlimited). Keys left out keep the plan's value.
    #[serde(default)]
    pub limits: BTreeMap<String, Option<i64>>,
    /// Feature key → on or off. Keys left out keep the plan's value.
    #[serde(default)]
    pub features: BTreeMap<String, bool>,
}

impl OverridesInput {
    fn is_empty(&self) -> bool {
        self.monthly_amount_minor.is_none()
            && self.annual_amount_minor.is_none()
            && self.collection_fee_bps.is_none()
            && self.limits.is_empty()
            && self.features.is_empty()
    }

    fn validate(&self) -> Result<()> {
        for (field, value) in [
            ("monthly_amount_minor", self.monthly_amount_minor),
            ("annual_amount_minor", self.annual_amount_minor),
        ] {
            if value.is_some_and(|v| !(0..=1_000_000_000).contains(&v)) {
                return Err(Error::validation(
                    field,
                    "must be between 0 and 1,000,000,000",
                ));
            }
        }
        if self
            .collection_fee_bps
            .is_some_and(|v| !(0..=1000).contains(&v))
        {
            return Err(Error::validation(
                "collection_fee_bps",
                "must be between 0 and 1000 (10%)",
            ));
        }
        for (key, value) in &self.limits {
            if !Limit::ALL.iter().any(|l| l.key() == key) {
                return Err(Error::validation("limits", format!("unknown limit {key}")));
            }
            if value.is_some_and(|v| !(0..=10_000_000).contains(&v)) {
                return Err(Error::validation(
                    "limits",
                    format!("{key} must be 0 or more"),
                ));
            }
        }
        for key in self.features.keys() {
            if !FEATURES.iter().any(|f| f.key() == key) {
                return Err(Error::validation(
                    "features",
                    format!("unknown feature {key}"),
                ));
            }
        }
        Ok(())
    }
}

/// Replaces an organisation's overrides; an empty input clears them. Takes
/// effect at once (a fee change applies to payments created from now on).
pub async fn set_overrides(
    pool: &PgPool,
    staff_id: Uuid,
    organization_id: Uuid,
    input: OverridesInput,
    ctx: &RequestContext,
) -> Result<()> {
    input.validate()?;
    let mut tx = pool.begin().await?;
    ensure_organization(&mut tx, organization_id).await?;
    let before: Option<Overrides> = sqlx::query_as(
        "SELECT monthly_amount_minor, annual_amount_minor, collection_fee_bps::bigint AS collection_fee_bps, limits, features
           FROM organization_plan_overrides WHERE organization_id = $1 FOR UPDATE",
    )
    .bind(organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let action = if input.is_empty() {
        sqlx::query("DELETE FROM organization_plan_overrides WHERE organization_id = $1")
            .bind(organization_id)
            .execute(&mut *tx)
            .await?;
        actions::PLAN_OVERRIDES_CLEARED
    } else {
        sqlx::query(
            "INSERT INTO organization_plan_overrides
                (organization_id, monthly_amount_minor, annual_amount_minor, collection_fee_bps,
                 limits, features, updated_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (organization_id) DO UPDATE
                SET monthly_amount_minor = $2, annual_amount_minor = $3, collection_fee_bps = $4,
                    limits = $5, features = $6, updated_by = $7, updated_at = now()",
        )
        .bind(organization_id)
        .bind(input.monthly_amount_minor)
        .bind(input.annual_amount_minor)
        .bind(input.collection_fee_bps.map(|v| v as i32))
        .bind(sqlx::types::Json(&input.limits))
        .bind(sqlx::types::Json(&input.features))
        .bind(staff_id)
        .execute(&mut *tx)
        .await?;
        actions::PLAN_OVERRIDES_SET
    };
    // Recorded like a plan change, so logs a shorter retention would drop are
    // kept for 30 days (the purge keeps the plan's own retention until then).
    let code = plan_limits::plan_code(&mut tx, organization_id).await?;
    sqlx::query(
        "INSERT INTO plan_changes (id, organization_id, from_plan, to_plan, changed_by)
         VALUES ($1, $2, $3, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(organization_id)
    .bind(&code)
    .bind(staff_id)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, action)
            .organization(organization_id)
            .target("organization", organization_id)
            .context(ctx)
            .metadata(json!({
                "before": before,
                "after": {
                    "monthly_amount_minor": input.monthly_amount_minor,
                    "annual_amount_minor": input.annual_amount_minor,
                    "collection_fee_bps": input.collection_fee_bps,
                    "limits": input.limits,
                    "features": input.features,
                },
            })),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct AddonInput {
    /// 0 removes the add-on.
    pub quantity: i32,
}

/// Sets how many of an add-on an organisation has. Only on the plans the
/// add-on is offered with. Billed on the next monthly invoice.
pub async fn set_addon(
    pool: &PgPool,
    staff_id: Uuid,
    organization_id: Uuid,
    addon_code: &str,
    input: AddonInput,
    ctx: &RequestContext,
) -> Result<()> {
    let addon = plan_limits::addon_config(addon_code).ok_or(Error::NotFound("add-on"))?;
    if !(0..=50).contains(&input.quantity) {
        return Err(Error::validation("quantity", "must be between 0 and 50"));
    }
    let mut tx = pool.begin().await?;
    ensure_organization(&mut tx, organization_id).await?;
    let before: i32 = sqlx::query_scalar(
        "SELECT quantity FROM organization_addons
          WHERE organization_id = $1 AND addon_code = $2 FOR UPDATE",
    )
    .bind(organization_id)
    .bind(addon_code)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or(0);
    if input.quantity > 0 {
        let plan = plan_limits::plan_code(&mut tx, organization_id).await?;
        if !addon.plans.contains(&plan) {
            return Err(Error::Conflict(format!(
                "{} is only offered on: {}",
                addon.name,
                addon.plans.join(", ")
            )));
        }
        sqlx::query(
            "INSERT INTO organization_addons (organization_id, addon_code, quantity, updated_by)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (organization_id, addon_code) DO UPDATE
                SET quantity = $3, updated_by = $4, updated_at = now()",
        )
        .bind(organization_id)
        .bind(addon_code)
        .bind(input.quantity)
        .bind(staff_id)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "DELETE FROM organization_addons WHERE organization_id = $1 AND addon_code = $2",
        )
        .bind(organization_id)
        .bind(addon_code)
        .execute(&mut *tx)
        .await?;
    }
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, actions::PLAN_ADDON_SET)
            .organization(organization_id)
            .target("organization", organization_id)
            .context(ctx)
            .metadata(json!({ "addon": addon_code, "from": before, "to": input.quantity })),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct HoldInput {
    /// Fix the holding period at this many hours; `null` goes back to the
    /// earned rule (48, or 24 once established).
    pub hold_hours: Option<i32>,
    /// Why; required when fixing it.
    #[serde(default)]
    pub note: String,
}

/// Fixes (or un-fixes) an organisation's holding period for new collections.
pub async fn set_hold(
    pool: &PgPool,
    staff_id: Uuid,
    organization_id: Uuid,
    input: HoldInput,
    ctx: &RequestContext,
) -> Result<()> {
    let note = input.note.trim();
    let mut tx = pool.begin().await?;
    ensure_organization(&mut tx, organization_id).await?;
    let before = settlement::hold_status(&mut tx, organization_id).await?;
    let action = match input.hold_hours {
        Some(hours) => {
            if !(1..=720).contains(&hours) {
                return Err(Error::validation("hold_hours", "must be between 1 and 720"));
            }
            if note.is_empty() || note.chars().count() > 300 {
                return Err(Error::validation("note", "must be 1 to 300 characters"));
            }
            sqlx::query(
                "INSERT INTO organization_hold_settings (organization_id, hold_hours, note, updated_by)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (organization_id) DO UPDATE
                    SET hold_hours = $2, note = $3, updated_by = $4, updated_at = now()",
            )
            .bind(organization_id)
            .bind(hours)
            .bind(note)
            .bind(staff_id)
            .execute(&mut *tx)
            .await?;
            actions::SETTLEMENT_HOLD_SET
        }
        None => {
            let removed =
                sqlx::query("DELETE FROM organization_hold_settings WHERE organization_id = $1")
                    .bind(organization_id)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
            if removed == 0 {
                return Err(Error::Conflict(
                    "the holding period isn't fixed for this organisation".into(),
                ));
            }
            actions::SETTLEMENT_HOLD_CLEARED
        }
    };
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(staff_id, action)
            .organization(organization_id)
            .target("organization", organization_id)
            .context(ctx)
            .metadata(json!({
                "from_hours": before.hold_hours,
                "was_fixed": before.fixed_by_staff,
                "to_hours": input.hold_hours,
                "note": note,
            })),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
