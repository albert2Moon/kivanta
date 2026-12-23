use axum::extract::State;
use kivanta_access::Permission;
use kivanta_audit::AuditLogEntry;
use kivanta_organizations::{Member, Organization, OrganizationMembership};
use kivanta_payments::plan_limits::{self, Limit};
use uuid::Uuid;

use axum::http::StatusCode;
use kivanta_access::MembershipAccess;
use kivanta_core::Error;
use kivanta_organizations::{
    branches::{self, Branch, BranchInput, BranchStatusInput},
    invitations::{self, CreateInvitationInput, Invitation},
    members::{self, ChangeRoleInput},
    profile::{self, UpdateProfileInput},
};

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

async fn manage_access(
    state: &AppState,
    current: &CurrentUser,
    organization_id: Uuid,
    permission: Permission,
) -> ApiResult<MembershipAccess> {
    Ok(kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        permission,
    )
    .await?)
}

/// Open invitations (pending or expired).
#[utoipa::path(get, operation_id = "organizations_list_invitations", path = "/v1/organizations/{organization_id}/invitations", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<Invitation>>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn list_invitations(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<Invitation>>>> {
    let access = manage_access(&state, &current, organization_id, Permission::MembersRead).await?;
    Ok(Data::new(invitations::list(&state.db, &access).await?))
}

/// Invite someone by email. The invitation email is sent by the worker.
#[utoipa::path(post, operation_id = "organizations_create_invitation", path = "/v1/organizations/{organization_id}/invitations", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = CreateInvitationInput,
    responses(
        (status = 201, body = Data<Invitation>),
        (status = 409, body = ErrorBody, description = "Already a member, or already invited"),
        (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody),
    ))]
pub async fn create_invitation(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<CreateInvitationInput>,
) -> ApiResult<(StatusCode, Json<Data<Invitation>>)> {
    let access =
        manage_access(&state, &current, organization_id, Permission::MembersManage).await?;
    state
        .auth_limiter
        .check(&format!("invite:org:{organization_id}"))
        .map_err(|retry_after_secs| Error::RateLimited { retry_after_secs })?;
    plan_limits::check(&state.db, access.organization_id, Limit::TeamMembers).await?;
    let invitation = invitations::create(&state.db, &access, input, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(invitation)))
}

/// Send the invitation again with a new link, valid for another 7 days.
#[utoipa::path(post, operation_id = "organizations_resend_invitation", path = "/v1/organizations/{organization_id}/invitations/{invitation_id}/resend", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("invitation_id" = Uuid, Path)),
    responses((status = 200, body = Data<Invitation>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn resend_invitation(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, invitation_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<Invitation>>> {
    let access =
        manage_access(&state, &current, organization_id, Permission::MembersManage).await?;
    state
        .auth_limiter
        .check(&format!("invite:resend:{invitation_id}"))
        .map_err(|retry_after_secs| Error::RateLimited { retry_after_secs })?;
    Ok(Data::new(
        invitations::resend(&state.db, &access, invitation_id, &current.ctx).await?,
    ))
}

#[utoipa::path(delete, operation_id = "organizations_revoke_invitation", path = "/v1/organizations/{organization_id}/invitations/{invitation_id}", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("invitation_id" = Uuid, Path)),
    responses((status = 204), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn revoke_invitation(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, invitation_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let access =
        manage_access(&state, &current, organization_id, Permission::MembersManage).await?;
    invitations::revoke(&state.db, &access, invitation_id, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Change a member's role. The owner's role and your own can't be changed.
#[utoipa::path(patch, operation_id = "organizations_change_member_role", path = "/v1/organizations/{organization_id}/members/{user_id}", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("user_id" = Uuid, Path)), request_body = ChangeRoleInput,
    responses((status = 204), (status = 409, body = ErrorBody), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn change_member_role(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, user_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<ChangeRoleInput>,
) -> ApiResult<StatusCode> {
    let access =
        manage_access(&state, &current, organization_id, Permission::MembersManage).await?;
    plan_limits::check_editable(
        &state.db,
        access.organization_id,
        Limit::TeamMembers,
        user_id,
    )
    .await?;
    members::change_role(&state.db, &access, user_id, input, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Remove a member. Their access ends immediately.
#[utoipa::path(delete, operation_id = "organizations_remove_member", path = "/v1/organizations/{organization_id}/members/{user_id}", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("user_id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn remove_member(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, user_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let access =
        manage_access(&state, &current, organization_id, Permission::MembersManage).await?;
    members::remove(&state.db, &access, user_id, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Update the organisation's profile. Legal details lock during and after verification.
#[utoipa::path(patch, operation_id = "organizations_update_profile", path = "/v1/organizations/{organization_id}", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = UpdateProfileInput,
    responses(
        (status = 200, body = Data<Organization>),
        (status = 409, body = ErrorBody, description = "Legal details are locked by verification"),
        (status = 422, body = ErrorBody), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody),
    ))]
pub async fn update_profile(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<UpdateProfileInput>,
) -> ApiResult<Json<Data<Organization>>> {
    let access = manage_access(
        &state,
        &current,
        organization_id,
        Permission::OrganizationUpdate,
    )
    .await?;
    Ok(Data::new(
        profile::update(&state.db, &access, input, &current.ctx).await?,
    ))
}

#[utoipa::path(get, operation_id = "organizations_list_branches", path = "/v1/organizations/{organization_id}/branches", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<Branch>>), (status = 404, body = ErrorBody)))]
pub async fn list_branches(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<Branch>>>> {
    let access = manage_access(
        &state,
        &current,
        organization_id,
        Permission::OrganizationRead,
    )
    .await?;
    Ok(Data::new(branches::list(&state.db, &access).await?))
}

#[utoipa::path(post, operation_id = "organizations_create_branch", path = "/v1/organizations/{organization_id}/branches", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = BranchInput,
    responses((status = 201, body = Data<Branch>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn create_branch(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<BranchInput>,
) -> ApiResult<(StatusCode, Json<Data<Branch>>)> {
    let access = manage_access(
        &state,
        &current,
        organization_id,
        Permission::OrganizationUpdate,
    )
    .await?;
    plan_limits::check(&state.db, access.organization_id, Limit::Branches).await?;
    Ok((
        StatusCode::CREATED,
        Data::new(branches::create(&state.db, &access, input, &current.ctx).await?),
    ))
}

#[utoipa::path(patch, operation_id = "organizations_update_branch", path = "/v1/organizations/{organization_id}/branches/{branch_id}", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("branch_id" = Uuid, Path)), request_body = BranchInput,
    responses((status = 200, body = Data<Branch>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update_branch(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, branch_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<BranchInput>,
) -> ApiResult<Json<Data<Branch>>> {
    let access = manage_access(
        &state,
        &current,
        organization_id,
        Permission::OrganizationUpdate,
    )
    .await?;
    plan_limits::check_editable(
        &state.db,
        access.organization_id,
        Limit::Branches,
        branch_id,
    )
    .await?;
    Ok(Data::new(
        branches::update(&state.db, &access, branch_id, input, &current.ctx).await?,
    ))
}

/// Archive or restore a branch.
#[utoipa::path(post, operation_id = "organizations_set_branch_status", path = "/v1/organizations/{organization_id}/branches/{branch_id}/status", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("branch_id" = Uuid, Path)), request_body = BranchStatusInput,
    responses((status = 200, body = Data<Branch>), (status = 409, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn set_branch_status(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, branch_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<BranchStatusInput>,
) -> ApiResult<Json<Data<Branch>>> {
    let access = manage_access(
        &state,
        &current,
        organization_id,
        Permission::OrganizationUpdate,
    )
    .await?;
    if input.status == branches::BranchStatus::Active {
        plan_limits::check(&state.db, access.organization_id, Limit::Branches).await?;
    }
    Ok(Data::new(
        branches::set_status(&state.db, &access, branch_id, input, &current.ctx).await?,
    ))
}

/// Two-factor requirement and how many active members still lack two-factor.
#[utoipa::path(get, operation_id = "organizations_security", path = "/v1/organizations/{organization_id}/security", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<kivanta_organizations::security::SecuritySettings>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn security(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<kivanta_organizations::security::SecuritySettings>>> {
    let access = manage_access(&state, &current, organization_id, Permission::MembersRead).await?;
    Ok(Data::new(
        kivanta_organizations::security::settings(&state.db, &access).await?,
    ))
}

/// Require two-factor sign-in for every member (owners only). Turning it on
/// needs your own two-factor; members without it are emailed and must set it
/// up before using the organisation. API keys are not affected.
#[utoipa::path(put, operation_id = "organizations_update_security", path = "/v1/organizations/{organization_id}/security", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    request_body = kivanta_organizations::security::SecurityInput,
    responses((status = 200, body = Data<Organization>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody)))]
pub async fn update_security(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<kivanta_organizations::security::SecurityInput>,
) -> ApiResult<Json<Data<Organization>>> {
    let access = manage_access(
        &state,
        &current,
        organization_id,
        Permission::OrganizationUpdate,
    )
    .await?;
    Ok(Data::new(
        kivanta_organizations::security::set_mfa_required(&state.db, &access, input, &current.ctx)
            .await?,
    ))
}
