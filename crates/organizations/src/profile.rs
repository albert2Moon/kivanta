//! Editing an organisation's profile.
//!
//! Contact details can change at any time. Legal details (name, registration
//! type, country) are what Kivanta verifies, so they lock once verification is
//! submitted or approved; changing them then goes through Kivanta support.

use kivanta_access::{MembershipAccess, Permission};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result,
    validation::{Validator, is_country_code, is_valid_email, normalize_email},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sqlx::PgPool;

use crate::{
    ORG_COLUMNS, Organization, OrganizationKind, VerificationStatus,
    onboarding::BusinessRegistrationType,
};

/// Fields to change; omitted fields stay as they are.
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct UpdateProfileInput {
    pub name: Option<String>,
    pub country_code: Option<String>,
    /// Business only.
    pub registration_type: Option<BusinessRegistrationType>,
    pub category: Option<String>,
    pub business_email: Option<String>,
    pub business_phone: Option<String>,
    pub address: Option<String>,
    pub representative_name: Option<String>,
    /// Developer only.
    pub use_case: Option<String>,
}

impl UpdateProfileInput {
    fn touches_legal_fields(&self) -> bool {
        self.name.is_some() || self.country_code.is_some() || self.registration_type.is_some()
    }
}

pub async fn update(
    pool: &PgPool,
    access: &MembershipAccess,
    input: UpdateProfileInput,
    ctx: &RequestContext,
) -> Result<Organization> {
    access.require(Permission::OrganizationUpdate)?;
    let mut tx = pool.begin().await?;
    let (kind, verification, profile): (OrganizationKind, VerificationStatus, Value) =
        sqlx::query_as(
            "SELECT kind, verification_status, profile FROM organizations WHERE id = $1 FOR UPDATE",
        )
        .bind(access.organization_id)
        .fetch_one(&mut *tx)
        .await?;

    if input.touches_legal_fields()
        && matches!(
            verification,
            VerificationStatus::Pending | VerificationStatus::Verified
        )
    {
        return Err(Error::PreconditionFailed(
            "the name, registration type and country can't change during or after verification; contact Kivanta to update them".into(),
        ));
    }

    let business = kind == OrganizationKind::Business;
    let mut v = Validator::new();
    let text = |value: &Option<String>| value.as_deref().map(str::trim).map(str::to_owned);
    let name = text(&input.name);
    let country = text(&input.country_code).map(|c| c.to_uppercase());
    if let Some(n) = &name {
        v.length("name", n, 2, 160);
    }
    if let Some(c) = &country {
        v.check(
            is_country_code(c),
            "country_code",
            "must be a 2-letter country code",
        );
    }
    let mut changes: Map<String, Value> = Map::new();
    if business {
        if let Some(rt) = input.registration_type {
            changes.insert(
                "registration_type".into(),
                Value::String(rt.as_str().into()),
            );
        }
        set_field(
            &mut changes,
            &mut v,
            "category",
            text(&input.category),
            1,
            80,
        );
        if let Some(email) = text(&input.business_email) {
            let email = normalize_email(&email);
            v.check(
                is_valid_email(&email),
                "business_email",
                "must be a valid email address",
            );
            changes.insert("business_email".into(), Value::String(email));
        }
        set_field(
            &mut changes,
            &mut v,
            "business_phone",
            text(&input.business_phone),
            7,
            20,
        );
        set_field(
            &mut changes,
            &mut v,
            "address",
            text(&input.address),
            3,
            300,
        );
        set_field(
            &mut changes,
            &mut v,
            "representative_name",
            text(&input.representative_name),
            2,
            200,
        );
    } else {
        set_field(
            &mut changes,
            &mut v,
            "use_case",
            text(&input.use_case),
            1,
            500,
        );
        let business_only = input.registration_type.is_some()
            || input.category.is_some()
            || input.business_email.is_some()
            || input.business_phone.is_some()
            || input.address.is_some()
            || input.representative_name.is_some();
        v.check(
            !business_only,
            "profile",
            "these details only apply to businesses",
        );
    }
    v.finish()?;

    let mut merged = profile.as_object().cloned().unwrap_or_default();
    let mut changed: Vec<String> = changes.keys().cloned().collect();
    merged.extend(changes);
    if name.is_some() {
        changed.push("name".into());
    }
    if country.is_some() {
        changed.push("country_code".into());
    }
    if changed.is_empty() {
        return Err(Error::validation("profile", "nothing to change"));
    }

    let organization = sqlx::query_as::<_, Organization>(&format!(
        "UPDATE organizations o SET name = coalesce($2, name), country_code = coalesce($3, country_code), profile = $4
          WHERE o.id = $1 RETURNING {ORG_COLUMNS}"
    ))
    .bind(access.organization_id)
    .bind(name)
    .bind(country)
    .bind(Value::Object(merged))
    .fetch_one(&mut *tx)
    .await?;
    changed.sort();
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(access.user_id, actions::ORGANIZATION_UPDATED)
            .organization(access.organization_id)
            .target("organization", access.organization_id)
            .context(ctx)
            .metadata(json!({ "fields": changed })),
    )
    .await?;
    tx.commit().await?;
    Ok(organization)
}

/// Validates a text field and records it as a change.
fn set_field(
    changes: &mut Map<String, Value>,
    v: &mut Validator,
    key: &str,
    value: Option<String>,
    min: usize,
    max: usize,
) {
    if let Some(value) = value {
        v.length(key, &value, min, max);
        changes.insert(key.to_owned(), Value::String(value));
    }
}
