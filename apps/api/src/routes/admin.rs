//! Platform administration. Authorised by platform roles only; organization
//! roles never grant access here.

use axum::extract::State;
use kivanta_access::PlatformPermission;
use kivanta_identity::User;
use kivanta_organizations::OrganizationAdminView;
use kivanta_outbox::OutboxStats;

use axum::http::StatusCode;
use kivanta_access::{StaffMember, StaffRole};
use kivanta_audit::{AuditEvent, AuditPage, AuditSearch, actions};
use kivanta_core::Error;
use kivanta_organizations::admin::{
    self as org_admin, OrganizationDetail, SuspensionInput, UserDetail,
};
use kivanta_organizations::staff_invitations::{
    self as staff_invites, InviteStaffInput, StaffInvitation,
};
use kivanta_outbox::DeadEvent;
use kivanta_projects::admin::{self as project_admin, LiveAccessInput, ProjectAdminView};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Path, Query},
    routes::Data,
    state::AppState,
};

/// Organisations, newest first (including closed ones), with search and
/// filters. Page with `before` = the last row's `created_at`.
#[utoipa::path(get, operation_id = "admin_organizations", path = "/v1/admin/organizations", tag = "admin", security(("session" = [])),
    params(kivanta_organizations::OrganizationListFilter),
    responses((status = 200, body = Data<Vec<OrganizationAdminView>>), (status = 404, body = ErrorBody)))]
pub async fn organizations(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<kivanta_organizations::OrganizationListFilter>,
) -> ApiResult<Json<Data<Vec<OrganizationAdminView>>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::OrganizationsRead,
    )
    .await?;
    Ok(Data::new(
        kivanta_organizations::admin_list(&state.db, &filter).await?,
    ))
}

/// Users, newest first, with search and a status filter. Page with
/// `before` = the last row's `created_at`.
#[utoipa::path(get, operation_id = "admin_users", path = "/v1/admin/users", tag = "admin", security(("session" = [])),
    params(kivanta_identity::users::UserListFilter),
    responses((status = 200, body = Data<Vec<User>>), (status = 404, body = ErrorBody)))]
pub async fn users(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<kivanta_identity::users::UserListFilter>,
) -> ApiResult<Json<Data<Vec<User>>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::UsersRead,
    )
    .await?;
    Ok(Data::new(
        kivanta_identity::users::list_all(&state.db, &filter).await?,
    ))
}

/// Background event pipeline health (outbox counts by status).
#[utoipa::path(get, operation_id = "admin_outbox", path = "/v1/admin/system/outbox", tag = "admin", security(("session" = [])),
    responses((status = 200, body = Data<OutboxStats>), (status = 404, body = ErrorBody)))]
pub async fn outbox(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<OutboxStats>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::SystemManage,
    )
    .await?;
    Ok(Data::new(kivanta_outbox::stats(&state.db).await?))
}

/* ------------------------------------------------------------- Control tools */

async fn platform(
    state: &AppState,
    current: &CurrentUser,
    permission: PlatformPermission,
) -> ApiResult<()> {
    kivanta_access::require_platform_permission(&state.db, current.user.id, permission).await?;
    Ok(())
}

#[utoipa::path(get, operation_id = "admin_organization_detail", path = "/v1/admin/organizations/{organization_id}", tag = "admin",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<OrganizationDetail>), (status = 404, body = ErrorBody)))]
pub async fn organization_detail(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Data<OrganizationDetail>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(
        org_admin::organization_detail(&state.db, id).await?,
    ))
}

/// Suspend (reason required) or reactivate an organisation. While suspended its
/// members lose access and its API keys stop working.
#[utoipa::path(post, operation_id = "admin_organization_suspension", path = "/v1/admin/organizations/{organization_id}/suspension", tag = "admin",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = SuspensionInput,
    responses((status = 200, body = Data<OrganizationDetail>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn organization_suspension(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
    Json(input): Json<SuspensionInput>,
) -> ApiResult<Json<Data<OrganizationDetail>>> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    Ok(Data::new(
        org_admin::set_organization_suspension(&state.db, current.user.id, id, input, &current.ctx)
            .await?,
    ))
}

#[utoipa::path(get, operation_id = "admin_user_detail", path = "/v1/admin/users/{user_id}", tag = "admin",
    security(("session" = [])), params(("user_id" = Uuid, Path)),
    responses((status = 200, body = Data<UserDetail>), (status = 404, body = ErrorBody)))]
pub async fn user_detail(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Data<UserDetail>>> {
    platform(&state, &current, PlatformPermission::UsersRead).await?;
    Ok(Data::new(org_admin::user_detail(&state.db, id).await?))
}

/// Suspend (reason required; signs them out everywhere) or restore a user.
#[utoipa::path(post, operation_id = "admin_user_suspension", path = "/v1/admin/users/{user_id}/suspension", tag = "admin",
    security(("session" = [])), params(("user_id" = Uuid, Path)), request_body = SuspensionInput,
    responses((status = 200, body = Data<UserDetail>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn user_suspension(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
    Json(input): Json<SuspensionInput>,
) -> ApiResult<Json<Data<UserDetail>>> {
    platform(&state, &current, PlatformPermission::UsersManage).await?;
    Ok(Data::new(
        org_admin::set_user_suspension(&state.db, current.user.id, id, input, &current.ctx).await?,
    ))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SessionsEnded {
    pub ended: u64,
}

/// Sign a user out of every device.
#[utoipa::path(post, operation_id = "admin_user_revoke_sessions", path = "/v1/admin/users/{user_id}/sessions/revoke", tag = "admin",
    security(("session" = [])), params(("user_id" = Uuid, Path)),
    responses((status = 200, body = Data<SessionsEnded>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn user_revoke_sessions(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Data<SessionsEnded>>> {
    platform(&state, &current, PlatformPermission::UsersManage).await?;
    let ended =
        org_admin::revoke_user_sessions(&state.db, current.user.id, id, &current.ctx).await?;
    Ok(Data::new(SessionsEnded { ended }))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ProjectsQuery {
    pub organization_id: Option<Uuid>,
}

#[utoipa::path(get, operation_id = "admin_projects", path = "/v1/admin/projects", tag = "admin",
    security(("session" = [])), params(ProjectsQuery),
    responses((status = 200, body = Data<Vec<ProjectAdminView>>), (status = 404, body = ErrorBody)))]
pub async fn projects(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(query): Query<ProjectsQuery>,
) -> ApiResult<Json<Data<Vec<ProjectAdminView>>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(
        project_admin::list(&state.db, query.organization_id).await?,
    ))
}

/// Approve or revoke live access for a project. Approval needs a verified
/// organisation; revoking stops the project's live keys immediately.
#[utoipa::path(post, operation_id = "admin_project_live_access", path = "/v1/admin/projects/{project_id}/live-access", tag = "admin",
    security(("session" = [])), params(("project_id" = Uuid, Path)), request_body = LiveAccessInput,
    responses((status = 200, body = Data<ProjectAdminView>), (status = 409, body = ErrorBody), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn project_live_access(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
    Json(input): Json<LiveAccessInput>,
) -> ApiResult<Json<Data<ProjectAdminView>>> {
    platform(&state, &current, PlatformPermission::OrganizationsManage).await?;
    Ok(Data::new(
        project_admin::set_live_access(&state.db, current.user.id, id, input, &current.ctx).await?,
    ))
}

#[utoipa::path(get, operation_id = "admin_staff", path = "/v1/admin/staff", tag = "admin",
    security(("session" = [])),
    responses((status = 200, body = Data<Vec<StaffMember>>), (status = 404, body = ErrorBody)))]
pub async fn staff(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<StaffMember>>>> {
    platform(&state, &current, PlatformPermission::UsersRead).await?;
    Ok(Data::new(kivanta_access::list_staff(&state.db).await?))
}

/// Pending staff invitations.
#[utoipa::path(get, operation_id = "admin_staff_invitations", path = "/v1/admin/staff/invitations", tag = "admin",
    security(("session" = [])),
    responses((status = 200, body = Data<Vec<StaffInvitation>>), (status = 404, body = ErrorBody)))]
pub async fn staff_invitations(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<StaffInvitation>>>> {
    platform(&state, &current, PlatformPermission::UsersRead).await?;
    Ok(Data::new(staff_invites::list(&state.db).await?))
}

/// Invite someone to Kivanta staff. They get an email to set up their account.
#[utoipa::path(post, operation_id = "admin_invite_staff", path = "/v1/admin/staff/invitations", tag = "admin",
    security(("session" = [])), request_body = InviteStaffInput,
    responses((status = 200, body = Data<StaffInvitation>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn invite_staff(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<InviteStaffInput>,
) -> ApiResult<Json<Data<StaffInvitation>>> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    Ok(Data::new(
        staff_invites::create(&state.db, current.user.id, input, &current.ctx).await?,
    ))
}

/// Send a staff invitation again with a new link.
#[utoipa::path(post, operation_id = "admin_resend_staff_invitation", path = "/v1/admin/staff/invitations/{invitation_id}/resend", tag = "admin",
    security(("session" = [])), params(("invitation_id" = Uuid, Path)),
    responses((status = 200, body = Data<StaffInvitation>), (status = 404, body = ErrorBody)))]
pub async fn resend_staff_invitation(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(invitation_id): Path<Uuid>,
) -> ApiResult<Json<Data<StaffInvitation>>> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    Ok(Data::new(
        staff_invites::resend(&state.db, current.user.id, invitation_id, &current.ctx).await?,
    ))
}

/// Cancel a staff invitation; its link stops working.
#[utoipa::path(delete, operation_id = "admin_revoke_staff_invitation", path = "/v1/admin/staff/invitations/{invitation_id}", tag = "admin",
    security(("session" = [])), params(("invitation_id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn revoke_staff_invitation(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(invitation_id): Path<Uuid>,
) -> ApiResult<axum::http::StatusCode> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    staff_invites::revoke(&state.db, current.user.id, invitation_id, &current.ctx).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct GrantStaffInput {
    /// Email of an existing Kivanta account.
    pub email: String,
    pub role: StaffRole,
}

/// Give an existing account a platform role.
#[utoipa::path(post, operation_id = "admin_grant_staff", path = "/v1/admin/staff", tag = "admin",
    security(("session" = [])), request_body = GrantStaffInput,
    responses((status = 200, body = Data<Vec<StaffMember>>), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn grant_staff(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<GrantStaffInput>,
) -> ApiResult<Json<Data<Vec<StaffMember>>>> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    let email = kivanta_core::validation::normalize_email(&input.email);
    let user_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(&state.db)
        .await?
        .ok_or(Error::NotFound("account with that email"))?;
    kivanta_access::grant_platform_role(
        &state.db,
        user_id,
        input.role.as_str(),
        Some(current.user.id),
    )
    .await?;
    kivanta_audit::record(
        &state.db,
        &AuditEvent::by_user(current.user.id, actions::PLATFORM_ROLE_GRANTED)
            .target("user", user_id)
            .context(&current.ctx)
            .metadata(json!({ "role": input.role })),
    )
    .await?;
    Ok(Data::new(kivanta_access::list_staff(&state.db).await?))
}

/// Remove a platform role. You can't remove your own, or the last super admin.
#[utoipa::path(delete, operation_id = "admin_revoke_staff", path = "/v1/admin/staff/{user_id}/{role}", tag = "admin",
    security(("session" = [])), params(("user_id" = Uuid, Path), ("role" = inline(StaffRole), Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn revoke_staff(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((user_id, role)): Path<(Uuid, StaffRole)>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    kivanta_access::revoke_platform_role(&state.db, current.user.id, user_id, role.as_str())
        .await?;
    kivanta_audit::record(
        &state.db,
        &AuditEvent::by_user(current.user.id, actions::PLATFORM_ROLE_REVOKED)
            .target("user", user_id)
            .context(&current.ctx)
            .metadata(json!({ "role": role })),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct AlertPhoneInput {
    /// Ugandan mobile number; `null` stops SMS alerts.
    pub phone: Option<String>,
}

/// Set or clear the phone a super admin gets live alerts on by SMS.
#[utoipa::path(put, operation_id = "admin_set_staff_alert_phone", path = "/v1/admin/staff/{user_id}/alert-phone", tag = "admin",
    security(("session" = [])), params(("user_id" = Uuid, Path)), request_body = AlertPhoneInput,
    responses((status = 200, body = Data<Vec<StaffMember>>), (status = 422, body = ErrorBody), (status = 409, body = ErrorBody), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn set_staff_alert_phone(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(user_id): Path<Uuid>,
    Json(input): Json<AlertPhoneInput>,
) -> ApiResult<Json<Data<Vec<StaffMember>>>> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    let phone = match input
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        Some(raw) => Some(
            kivanta_providers::Msisdn::parse_ug(raw)
                .map_err(|_| {
                    Error::Validation(vec![kivanta_core::FieldError::new(
                        "phone",
                        "must be a Ugandan mobile number",
                    )])
                })?
                .as_str()
                .to_owned(),
        ),
        None => None,
    };
    let super_admin: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM platform_role_assignments a JOIN roles r ON r.id = a.role_id
                         WHERE a.user_id = $1 AND r.key = 'platform_super_admin')",
    )
    .bind(user_id)
    .fetch_one(&state.db)
    .await?;
    if !super_admin {
        return Err(Error::Conflict(
            "only super admins get alerts; give them that role first".into(),
        )
        .into());
    }
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE users SET alert_phone = $2 WHERE id = $1")
        .bind(user_id)
        .bind(&phone)
        .execute(&mut *tx)
        .await?;
    kivanta_audit::record(
        &mut *tx,
        &AuditEvent::by_user(current.user.id, actions::STAFF_ALERT_PHONE_CHANGED)
            .target("user", user_id)
            .context(&current.ctx)
            // The last three digits are enough to tell numbers apart.
            .metadata(
                json!({ "phone_ending": phone.as_ref().map(|p| p[p.len() - 3..].to_owned()) }),
            ),
    )
    .await?;
    tx.commit().await?;
    Ok(Data::new(kivanta_access::list_staff(&state.db).await?))
}

/// Platform-wide audit log, newest first.
#[utoipa::path(get, operation_id = "admin_audit_logs", path = "/v1/admin/audit-logs", tag = "admin",
    security(("session" = [])), params(AuditSearch),
    responses((status = 200, body = Data<AuditPage>), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn audit_logs(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<AuditSearch>,
) -> ApiResult<Json<Data<AuditPage>>> {
    platform(&state, &current, PlatformPermission::AuditRead).await?;
    Ok(Data::new(kivanta_audit::search(&state.db, &filter).await?))
}

/// Background jobs that exhausted their retries.
#[utoipa::path(get, operation_id = "admin_dead_events", path = "/v1/admin/system/dead-events", tag = "admin",
    security(("session" = [])),
    responses((status = 200, body = Data<Vec<DeadEvent>>), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn dead_events(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<DeadEvent>>>> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    Ok(Data::new(
        kivanta_outbox::dead_events(&state.db, 100).await?,
    ))
}

/// Put a failed job back in the queue with a fresh set of attempts.
#[utoipa::path(post, operation_id = "admin_retry_event", path = "/v1/admin/system/dead-events/{event_id}/retry", tag = "admin",
    security(("session" = [])), params(("event_id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn retry_event(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::SystemManage).await?;
    if !kivanta_outbox::retry(&state.db, id).await? {
        return Err(Error::NotFound("failed job").into());
    }
    kivanta_audit::record(
        &state.db,
        &AuditEvent::by_user(current.user.id, actions::SYSTEM_EVENT_RETRIED)
            .target("outbox_event", id)
            .context(&current.ctx),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
