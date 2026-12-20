use axum::{extract::State, http::StatusCode};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_core::Error;
use kivanta_payments::plan_limits::{self, Limit};
use kivanta_projects::{
    CreateProjectInput, Project, ProjectStatusInput,
    api_keys::{self, ApiKey, CreateApiKeyInput, CreatedApiKey},
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Path, Query},
    routes::Data,
    state::AppState,
};

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ProjectListQuery {
    /// Organization whose projects to list. Membership is verified server-side.
    pub organization_id: Uuid,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateProjectRequest {
    pub organization_id: Uuid,
    pub name: String,
    pub description: Option<String>,
}

/// Resolves the organization that owns `project_id` and authorises the caller in it.
/// Projects of organizations the caller is not a member of are reported as missing.
pub(crate) async fn project_access(
    state: &AppState,
    current: &CurrentUser,
    project_id: Uuid,
    permission: Permission,
) -> Result<MembershipAccess, Error> {
    let organization_id = kivanta_projects::owning_organization(&state.db, project_id)
        .await?
        .ok_or(Error::NotFound("project"))?;
    kivanta_access::require_org_permission(&state.db, current.user.id, organization_id, permission)
        .await
        .map_err(|e| match e {
            Error::NotFound(_) => Error::NotFound("project"),
            other => other,
        })
}

#[utoipa::path(get, operation_id = "projects_list", path = "/v1/projects", tag = "projects", security(("session" = [])),
    params(ProjectListQuery),
    responses((status = 200, body = Data<Vec<Project>>), (status = 404, body = ErrorBody)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(query): Query<ProjectListQuery>,
) -> ApiResult<Json<Data<Vec<Project>>>> {
    let access = kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        query.organization_id,
        Permission::ProjectsRead,
    )
    .await?;
    Ok(Data::new(kivanta_projects::list(&state.db, &access).await?))
}

#[utoipa::path(post, operation_id = "projects_create", path = "/v1/projects", tag = "projects", security(("session" = [])),
    request_body = CreateProjectRequest,
    responses((status = 201, body = Data<Project>), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<CreateProjectRequest>,
) -> ApiResult<(StatusCode, Json<Data<Project>>)> {
    let access = kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        input.organization_id,
        Permission::ProjectsManage,
    )
    .await?;
    plan_limits::check(&state.db, access.organization_id, Limit::Projects).await?;
    let project = kivanta_projects::create(
        &state.db,
        &access,
        CreateProjectInput {
            name: input.name,
            description: input.description,
        },
        &current.ctx,
    )
    .await?;
    Ok((StatusCode::CREATED, Data::new(project)))
}

#[utoipa::path(get, operation_id = "projects_get", path = "/v1/projects/{project_id}", tag = "projects", security(("session" = [])),
    params(("project_id" = Uuid, Path)),
    responses((status = 200, body = Data<Project>), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Data<Project>>> {
    let access = project_access(&state, &current, project_id, Permission::ProjectsRead).await?;
    Ok(Data::new(
        kivanta_projects::get(&state.db, &access, project_id).await?,
    ))
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateProjectRequest {
    pub name: String,
    pub description: Option<String>,
}

/// Rename a project or change its description. The slug does not change.
#[utoipa::path(patch, operation_id = "projects_update", path = "/v1/projects/{project_id}", tag = "projects", security(("session" = [])),
    params(("project_id" = Uuid, Path)), request_body = UpdateProjectRequest,
    responses((status = 200, body = Data<Project>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(project_id): Path<Uuid>,
    Json(input): Json<UpdateProjectRequest>,
) -> ApiResult<Json<Data<Project>>> {
    let access = project_access(&state, &current, project_id, Permission::ProjectsManage).await?;
    plan_limits::check_editable(
        &state.db,
        access.organization_id,
        Limit::Projects,
        project_id,
    )
    .await?;
    Ok(Data::new(
        kivanta_projects::update(
            &state.db,
            &access,
            project_id,
            CreateProjectInput {
                name: input.name,
                description: input.description,
            },
            &current.ctx,
        )
        .await?,
    ))
}

/// Archive or restore a project. Keys of an archived project stop working until it is restored.
#[utoipa::path(post, operation_id = "projects_set_status", path = "/v1/projects/{project_id}/status", tag = "projects", security(("session" = [])),
    params(("project_id" = Uuid, Path)), request_body = ProjectStatusInput,
    responses((status = 200, body = Data<Project>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn set_status(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(project_id): Path<Uuid>,
    Json(input): Json<ProjectStatusInput>,
) -> ApiResult<Json<Data<Project>>> {
    let access = project_access(&state, &current, project_id, Permission::ProjectsManage).await?;
    if input.status == kivanta_projects::ProjectStatus::Active {
        plan_limits::check(&state.db, access.organization_id, Limit::Projects).await?;
    }
    Ok(Data::new(
        kivanta_projects::set_status(&state.db, &access, project_id, input, &current.ctx).await?,
    ))
}

#[utoipa::path(get, operation_id = "projects_list_api_keys", path = "/v1/projects/{project_id}/api-keys", tag = "api-keys",
    security(("session" = [])), params(("project_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<ApiKey>>), (status = 404, body = ErrorBody)))]
pub async fn list_api_keys(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<ApiKey>>>> {
    let access = project_access(&state, &current, project_id, Permission::ApiKeysRead).await?;
    Ok(Data::new(
        api_keys::list(&state.db, &access, project_id).await?,
    ))
}

/// Create a secret key. The `secret` is returned only in this response.
#[utoipa::path(post, operation_id = "projects_create_api_key", path = "/v1/projects/{project_id}/api-keys", tag = "api-keys",
    security(("session" = [])), params(("project_id" = Uuid, Path)), request_body = CreateApiKeyInput,
    responses(
        (status = 201, body = Data<CreatedApiKey>),
        (status = 409, body = ErrorBody, description = "Live keys require a verified organization"),
        (status = 404, body = ErrorBody),
    ))]
pub async fn create_api_key(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(project_id): Path<Uuid>,
    Json(input): Json<CreateApiKeyInput>,
) -> ApiResult<(StatusCode, Json<Data<CreatedApiKey>>)> {
    let access = project_access(&state, &current, project_id, Permission::ApiKeysManage).await?;
    plan_limits::check_editable(
        &state.db,
        access.organization_id,
        Limit::Projects,
        project_id,
    )
    .await?;
    let created = api_keys::create(&state.db, &access, project_id, input, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(created)))
}

#[utoipa::path(delete, operation_id = "projects_revoke_api_key", path = "/v1/projects/{project_id}/api-keys/{key_id}", tag = "api-keys",
    security(("session" = [])), params(("project_id" = Uuid, Path), ("key_id" = Uuid, Path)),
    responses((status = 200, body = Data<ApiKey>), (status = 404, body = ErrorBody)))]
pub async fn revoke_api_key(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((project_id, key_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<Data<ApiKey>>> {
    let access = project_access(&state, &current, project_id, Permission::ApiKeysManage).await?;
    Ok(Data::new(
        api_keys::revoke(&state.db, &access, project_id, key_id, &current.ctx).await?,
    ))
}

/// Requests made with this project's API keys (metadata only), newest first.
/// Kept 30 days.
#[utoipa::path(get, operation_id = "projects_request_logs", path = "/v1/projects/{project_id}/request-logs", tag = "projects",
    security(("session" = [])), params(("project_id" = Uuid, Path), kivanta_projects::request_logs::RequestLogFilter),
    responses((status = 200, body = Data<Vec<kivanta_projects::request_logs::RequestLog>>), (status = 404, body = ErrorBody)))]
pub async fn request_logs(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(project_id): Path<Uuid>,
    crate::extract::Query(filter): crate::extract::Query<
        kivanta_projects::request_logs::RequestLogFilter,
    >,
) -> ApiResult<Json<Data<Vec<kivanta_projects::request_logs::RequestLog>>>> {
    let access = project_access(&state, &current, project_id, Permission::ProjectsRead).await?;
    let days = plan_limits::retention_days(&state.db, access.organization_id).await?;
    Ok(Data::new(
        kivanta_projects::request_logs::list(&state.db, project_id, &filter, days).await?,
    ))
}

/// Daily requests, payments and messages per project, for the last 1–30 days.
#[utoipa::path(get, operation_id = "organization_usage", path = "/v1/organizations/{organization_id}/usage", tag = "projects",
    security(("session" = [])), params(("organization_id" = Uuid, Path), kivanta_payments::usage::UsageQuery),
    responses((status = 200, body = Data<Vec<kivanta_payments::usage::UsageDay>>), (status = 404, body = ErrorBody)))]
pub async fn usage(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    crate::extract::Query(query): crate::extract::Query<kivanta_payments::usage::UsageQuery>,
) -> ApiResult<Json<Data<Vec<kivanta_payments::usage::UsageDay>>>> {
    kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        Permission::ProjectsRead,
    )
    .await?;
    Ok(Data::new(
        kivanta_payments::usage::daily(&state.db, organization_id, &query).await?,
    ))
}
