//! Onboarding: saves draft progress, then — on completion — creates the
//! organization (and, for developers, the first project) in one transaction.
//!
//! Completion never marks anything as verified. Business organizations get a
//! `verification_records` row in `not_started` state; developers request
//! verification later, when they ask for live access.

use chrono::{DateTime, Utc};
use kivanta_audit::{AuditEvent, actions};
use kivanta_core::{
    Error, RequestContext, Result, text_enum,
    validation::{Validator, is_country_code, is_valid_email, normalize_email},
};
use kivanta_projects::{CreateProjectInput, Project};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{NewOrganization, Organization, OrganizationKind};

text_enum! {
    pub enum AccountType {
        Developer => "developer",
        Business => "business",
    }
}

text_enum! {
    pub enum OnboardingStatus {
        InProgress => "in_progress",
        Completed => "completed",
        Abandoned => "abandoned",
    }
}

text_enum! {
    pub enum BusinessRegistrationType {
        SoleProprietorship => "sole_proprietorship",
        Partnership => "partnership",
        LimitedCompany => "limited_company",
        Ngo => "ngo",
        Other => "other",
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OnboardingRecord {
    pub id: Uuid,
    pub account_type: AccountType,
    pub current_step: String,
    pub status: OnboardingStatus,
    #[schema(value_type = std::collections::HashMap<String, String>)]
    pub data: Value,
    pub organization_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

const RECORD_COLUMNS: &str = "id, account_type, current_step, status, data, organization_id, \
                              created_at, updated_at, completed_at";

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct SaveOnboardingInput {
    pub account_type: AccountType,
    pub current_step: String,
    /// Draft form values (flat object of strings). Do not send documents or secrets.
    #[schema(value_type = std::collections::HashMap<String, String>)]
    pub data: Value,
}

const MAX_DRAFT_BYTES: usize = 16 * 1024;
const FORBIDDEN_KEY_FRAGMENTS: &[&str] = &["password", "secret", "token", "pin"];

/// Latest onboarding record for the user (in progress or most recently completed).
pub async fn current(pool: &PgPool, user_id: Uuid) -> Result<Option<OnboardingRecord>> {
    Ok(sqlx::query_as::<_, OnboardingRecord>(&format!(
        "SELECT {RECORD_COLUMNS} FROM onboarding_records WHERE user_id = $1
          ORDER BY (status = 'in_progress') DESC, updated_at DESC LIMIT 1"
    ))
    .bind(user_id)
    .fetch_optional(pool)
    .await?)
}

pub async fn save(
    pool: &PgPool,
    user_id: Uuid,
    input: SaveOnboardingInput,
) -> Result<OnboardingRecord> {
    let mut v = Validator::new();
    v.length("current_step", &input.current_step, 1, 40).check(
        input
            .current_step
            .chars()
            .all(|c| c.is_ascii_lowercase() || c == '-'),
        "current_step",
        "must contain only lowercase letters and dashes",
    );
    match &input.data {
        Value::Object(map) => {
            v.check(
                serde_json::to_vec(map)
                    .map(|b| b.len())
                    .unwrap_or(usize::MAX)
                    <= MAX_DRAFT_BYTES,
                "data",
                "is too large",
            );
            v.check(
                map.iter().all(|(k, val)| {
                    let k = k.to_lowercase();
                    !FORBIDDEN_KEY_FRAGMENTS.iter().any(|f| k.contains(f))
                        && matches!(val, Value::String(_) | Value::Null | Value::Bool(_))
                }),
                "data",
                "must be a flat object of non-sensitive text values",
            );
        }
        _ => {
            v.check(false, "data", "must be an object");
        }
    }
    v.finish()?;

    Ok(sqlx::query_as::<_, OnboardingRecord>(&format!(
        "INSERT INTO onboarding_records (id, user_id, account_type, current_step, data)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (user_id) WHERE status = 'in_progress'
         DO UPDATE SET account_type = EXCLUDED.account_type,
                       current_step = EXCLUDED.current_step,
                       data = EXCLUDED.data
         RETURNING {RECORD_COLUMNS}"
    ))
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(input.account_type)
    .bind(input.current_step.trim())
    .bind(&input.data)
    .fetch_one(pool)
    .await?)
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct OnboardingCompletion {
    pub organization: Organization,
    /// The initial project (developer onboarding only).
    pub project: Option<Project>,
}

/// Validates the saved draft and creates the organization atomically.
pub async fn complete(
    pool: &PgPool,
    user_id: Uuid,
    ctx: &RequestContext,
) -> Result<OnboardingCompletion> {
    let mut tx = pool.begin().await?;
    let record = sqlx::query_as::<_, OnboardingRecord>(&format!(
        "SELECT {RECORD_COLUMNS} FROM onboarding_records
          WHERE user_id = $1 AND status = 'in_progress' FOR UPDATE"
    ))
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| Error::PreconditionFailed("there is no onboarding in progress".into()))?;

    let empty = Map::new();
    let data = record.data.as_object().unwrap_or(&empty);
    let field = |name: &str| {
        data.get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
    };

    let (organization, project) = match record.account_type {
        AccountType::Developer => {
            let mut v = Validator::new();
            v.length("data.organization_name", field("organization_name"), 2, 160)
                .length("data.phone", field("phone"), 7, 20)
                .length("data.use_case", field("use_case"), 1, 500)
                .length("data.project_name", field("project_name"), 2, 120)
                .check(
                    is_country_code(field("country_code")),
                    "data.country_code",
                    "must be a 2-letter country code",
                );
            v.finish()?;

            let org = crate::insert_with_owner(
                &mut tx,
                user_id,
                NewOrganization {
                    name: field("organization_name"),
                    kind: OrganizationKind::Developer,
                    country_code: field("country_code"),
                    profile: json!({ "use_case": field("use_case") }),
                },
                ctx,
            )
            .await?;
            let project_input = CreateProjectInput {
                name: field("project_name").to_owned(),
                description: None,
            };
            kivanta_projects::validate_project_input(&project_input)?;
            let project =
                kivanta_projects::insert(&mut tx, org.id, user_id, &project_input, ctx).await?;
            sqlx::query("UPDATE users SET phone = $2 WHERE id = $1 AND phone IS NULL")
                .bind(user_id)
                .bind(field("phone"))
                .execute(&mut *tx)
                .await?;
            (org, Some(project))
        }
        AccountType::Business => {
            let business_email = normalize_email(field("business_email"));
            let mut v = Validator::new();
            v.length("data.business_name", field("business_name"), 2, 160)
                .check(
                    field("registration_type")
                        .parse::<BusinessRegistrationType>()
                        .is_ok(),
                    "data.registration_type",
                    "must be a supported registration type",
                )
                .length("data.category", field("category"), 1, 80)
                .check(
                    is_valid_email(&business_email),
                    "data.business_email",
                    "must be a valid email address",
                )
                .length("data.business_phone", field("business_phone"), 7, 20)
                .length("data.address", field("address"), 3, 300)
                .length(
                    "data.representative_name",
                    field("representative_name"),
                    2,
                    200,
                )
                .check(
                    is_country_code(field("country_code")),
                    "data.country_code",
                    "must be a 2-letter country code",
                );
            v.finish()?;

            let org = crate::insert_with_owner(
                &mut tx,
                user_id,
                NewOrganization {
                    name: field("business_name"),
                    kind: OrganizationKind::Business,
                    country_code: field("country_code"),
                    profile: json!({
                        "registration_type": field("registration_type"),
                        "category": field("category"),
                        "business_email": business_email,
                        "business_phone": field("business_phone"),
                        "address": field("address"),
                        "representative_name": field("representative_name"),
                    }),
                },
                ctx,
            )
            .await?;
            sqlx::query(
                "INSERT INTO verification_records (id, organization_id, kind) VALUES ($1, $2, 'business_kyb')",
            )
            .bind(Uuid::now_v7())
            .bind(org.id)
            .execute(&mut *tx)
            .await?;
            (org, None)
        }
    };

    sqlx::query(
        "UPDATE onboarding_records
            SET status = 'completed', completed_at = now(), organization_id = $2, current_step = 'complete'
          WHERE id = $1",
    )
    .bind(record.id)
    .bind(organization.id)
    .execute(&mut *tx)
    .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(user_id, actions::ONBOARDING_COMPLETED)
            .organization(organization.id)
            .target("onboarding_record", record.id)
            .context(ctx)
            .metadata(json!({ "account_type": record.account_type })),
    )
    .await?;
    tx.commit().await?;
    Ok(OnboardingCompletion {
        organization,
        project,
    })
}
