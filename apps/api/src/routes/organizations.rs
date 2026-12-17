use axum::extract::State;
use kivanta_access::Permission;
use kivanta_audit::AuditLogEntry;
use kivanta_organizations::{Member, Organization, OrganizationMembership};
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Path},
    routes::Data,
    state::AppState,
};

/// Organizations the caller belongs to, with their role.
#[utoipa::path(get, operation_id = "organizations_list", path = "/v1/organizations", tag = "organizations", security(("session" = [])),
    responses((status = 200, body = Data<Vec<OrganizationMembership>>), (status = 401, body = ErrorBody)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<OrganizationMembership>>>> {
    Ok(Data::new(
        kivanta_organizations::list_for_user(&state.db, current.user.id).await?,
    ))
}

#[utoipa::path(get, operation_id = "organizations_get", path = "/v1/organizations/{organization_id}", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Organization>), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Organization>>> {
    let access = kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        Permission::OrganizationRead,
    )
    .await?;
    Ok(Data::new(
        kivanta_organizations::get(&state.db, &access).await?,
    ))
}

#[utoipa::path(get, operation_id = "organizations_members", path = "/v1/organizations/{organization_id}/members", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<Member>>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn members(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<Member>>>> {
    let access = kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        Permission::MembersRead,
    )
    .await?;
    Ok(Data::new(
        kivanta_organizations::list_members(&state.db, &access).await?,
    ))
}

/// The 100 most recent audit entries for the organization.
#[utoipa::path(get, operation_id = "organizations_audit_logs", path = "/v1/organizations/{organization_id}/audit-logs", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<AuditLogEntry>>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn audit_logs(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<AuditLogEntry>>>> {
    let access = kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        Permission::AuditRead,
    )
    .await?;
    Ok(Data::new(
        kivanta_audit::list_for_organization(&state.db, access.organization_id, 100).await?,
    ))
}
