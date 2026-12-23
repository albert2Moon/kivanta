//! Control casework: customer cases, assignments and staff notes.
//!
//! Reading needs any staff role (`platform.organizations.read`); logging cases,
//! assigning and noting need `platform.cases.manage` (super admins and support).

use axum::{extract::State, http::StatusCode};
use kivanta_access::PlatformPermission;
use kivanta_payments::casework::{
    self, AssignInput, Assignee, CaseDetail, CaseFilter, CaseList, CaseUpdate, MyWorkItem, NewCase,
    NoteInput, WorkItem, WorkSummary, WorkTarget,
};
use serde::Serialize;
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Path, Query},
    routes::Data,
    state::AppState,
};

async fn platform(
    state: &AppState,
    current: &CurrentUser,
    permission: PlatformPermission,
) -> ApiResult<()> {
    kivanta_access::require_platform_permission(&state.db, current.user.id, permission).await?;
    Ok(())
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct Created {
    pub id: Uuid,
}

/// Cases, highest priority and oldest first (default: not yet resolved).
#[utoipa::path(get, operation_id = "control_cases", path = "/v1/admin/cases", tag = "admin",
    security(("session" = [])), params(CaseFilter),
    responses((status = 200, body = Data<CaseList>), (status = 404, body = ErrorBody)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<CaseFilter>,
) -> ApiResult<Json<Data<CaseList>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(
        casework::list_cases(&state.db, current.user.id, &filter).await?,
    ))
}

/// Log a customer complaint or dispute.
#[utoipa::path(post, operation_id = "control_case_open", path = "/v1/admin/cases", tag = "admin",
    security(("session" = [])), request_body = NewCase,
    responses((status = 201, body = Data<Created>), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn open(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<NewCase>,
) -> ApiResult<(StatusCode, Json<Data<Created>>)> {
    platform(&state, &current, PlatformPermission::CasesManage).await?;
    let id = casework::open_case(&state.db, current.user.id, input, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(Created { id })))
}

#[utoipa::path(get, operation_id = "control_case", path = "/v1/admin/cases/{case_id}", tag = "admin",
    security(("session" = [])), params(("case_id" = Uuid, Path)),
    responses((status = 200, body = Data<CaseDetail>), (status = 404, body = ErrorBody)))]
pub async fn detail(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(case_id): Path<Uuid>,
) -> ApiResult<Json<Data<CaseDetail>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(casework::case_detail(&state.db, case_id).await?))
}

/// Change status, priority or category. Resolving needs a resolution.
#[utoipa::path(patch, operation_id = "control_case_update", path = "/v1/admin/cases/{case_id}", tag = "admin",
    security(("session" = [])), params(("case_id" = Uuid, Path)), request_body = CaseUpdate,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(case_id): Path<Uuid>,
    Json(input): Json<CaseUpdate>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::CasesManage).await?;
    casework::update_case(&state.db, current.user.id, case_id, input, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Unfinished items assigned to you, across every queue.
#[utoipa::path(get, operation_id = "control_my_work", path = "/v1/admin/work/mine", tag = "admin",
    security(("session" = [])),
    responses((status = 200, body = Data<Vec<MyWorkItem>>), (status = 404, body = ErrorBody)))]
pub async fn mine(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<MyWorkItem>>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(
        casework::my_work(&state.db, current.user.id).await?,
    ))
}

/// Active staff who can be assigned work.
#[utoipa::path(get, operation_id = "control_assignees", path = "/v1/admin/work/assignees", tag = "admin",
    security(("session" = [])),
    responses((status = 200, body = Data<Vec<Assignee>>), (status = 404, body = ErrorBody)))]
pub async fn assignees(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<Assignee>>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(casework::assignees(&state.db).await?))
}

/// Assignee and note count for every item of one kind that has either.
#[utoipa::path(get, operation_id = "control_work_summaries", path = "/v1/admin/work/{target_type}", tag = "admin",
    security(("session" = [])), params(("target_type" = WorkTarget, Path)),
    responses((status = 200, body = Data<Vec<WorkSummary>>), (status = 404, body = ErrorBody)))]
pub async fn summaries(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(target): Path<WorkTarget>,
) -> ApiResult<Json<Data<Vec<WorkSummary>>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(casework::summaries(&state.db, target).await?))
}

/// Who is working one item, and its staff notes.
#[utoipa::path(get, operation_id = "control_work_item", path = "/v1/admin/work/{target_type}/{target_id}", tag = "admin",
    security(("session" = [])), params(("target_type" = WorkTarget, Path), ("target_id" = Uuid, Path)),
    responses((status = 200, body = Data<WorkItem>), (status = 404, body = ErrorBody)))]
pub async fn item(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((target, id)): Path<(WorkTarget, Uuid)>,
) -> ApiResult<Json<Data<WorkItem>>> {
    platform(&state, &current, PlatformPermission::OrganizationsRead).await?;
    Ok(Data::new(casework::work_item(&state.db, target, id).await?))
}

/// Assign an item to a staff member (emailed if it isn't you), or unassign it.
#[utoipa::path(put, operation_id = "control_work_assign", path = "/v1/admin/work/{target_type}/{target_id}/assignee", tag = "admin",
    security(("session" = [])), params(("target_type" = WorkTarget, Path), ("target_id" = Uuid, Path)),
    request_body = AssignInput,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn assign(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((target, id)): Path<(WorkTarget, Uuid)>,
    Json(input): Json<AssignInput>,
) -> ApiResult<StatusCode> {
    platform(&state, &current, PlatformPermission::CasesManage).await?;
    casework::assign(&state.db, current.user.id, target, id, input, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Add a staff note. Notes can't be edited or deleted.
#[utoipa::path(post, operation_id = "control_work_note", path = "/v1/admin/work/{target_type}/{target_id}/notes", tag = "admin",
    security(("session" = [])), params(("target_type" = WorkTarget, Path), ("target_id" = Uuid, Path)),
    request_body = NoteInput,
    responses((status = 201, body = Data<Created>), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn note(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((target, id)): Path<(WorkTarget, Uuid)>,
    Json(input): Json<NoteInput>,
) -> ApiResult<(StatusCode, Json<Data<Created>>)> {
    platform(&state, &current, PlatformPermission::CasesManage).await?;
    let id =
        casework::add_note(&state.db, current.user.id, target, id, input, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(Created { id })))
}
