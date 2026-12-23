//! Data exports and account closure, for a person and for an organisation.

use axum::{
    extract::State,
    http::{HeaderName, StatusCode, header},
};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_identity::closure::{self, CloseAccountInput};
use kivanta_payments::{
    closure::{self as org_closure, CloseOrganizationInput, ClosureCheck},
    exports::{self, DataExport, ExportFile},
};
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Path},
    routes::{Data, auth::rate_limit},
    state::AppState,
};

type ZipResponse = ([(HeaderName, String); 3], Vec<u8>);

fn zip_response(file: ExportFile) -> ZipResponse {
    (
        [
            (header::CONTENT_TYPE, "application/zip".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", file.filename),
            ),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ],
        file.bytes,
    )
}

/// Owners pass this; the owner-only check happens in the domain.
async fn org_access(
    state: &AppState,
    current: &CurrentUser,
    organization_id: Uuid,
) -> ApiResult<MembershipAccess> {
    Ok(kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        Permission::OrganizationUpdate,
    )
    .await?)
}

/// Your recent data exports (newest first).
#[utoipa::path(get, operation_id = "me_exports", path = "/v1/me/exports", tag = "identity",
    security(("session" = [])),
    responses((status = 200, body = Data<Vec<DataExport>>), (status = 401, body = ErrorBody)))]
pub async fn my_exports(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Vec<DataExport>>>> {
    Ok(Data::new(
        exports::list_personal(&state.db, current.user.id).await?,
    ))
}

/// Ask for a ZIP of your own data. You're emailed when it's ready; it can be
/// downloaded for 7 days.
#[utoipa::path(post, operation_id = "me_request_export", path = "/v1/me/exports", tag = "identity",
    security(("session" = [])),
    responses((status = 201, body = Data<DataExport>), (status = 401, body = ErrorBody), (status = 409, body = ErrorBody)))]
pub async fn request_my_export(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<(StatusCode, Json<Data<DataExport>>)> {
    let export = exports::request_personal(&state.db, current.user.id, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(export)))
}

/// Download one of your ready exports.
#[utoipa::path(get, operation_id = "me_download_export", path = "/v1/me/exports/{export_id}/download", tag = "identity",
    security(("session" = [])), params(("export_id" = Uuid, Path)),
    responses((status = 200, content_type = "application/zip", body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn download_my_export(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(export_id): Path<Uuid>,
) -> ApiResult<ZipResponse> {
    Ok(zip_response(
        exports::download_personal(&state.db, current.user.id, export_id, &current.ctx).await?,
    ))
}

/// Close your account: you're signed out everywhere and your name, email and
/// phone are removed. Refused while you're the only owner of an open
/// organisation.
#[utoipa::path(post, operation_id = "me_close_account", path = "/v1/me/close", tag = "identity",
    security(("session" = [])), request_body = CloseAccountInput,
    responses((status = 204), (status = 401, body = ErrorBody), (status = 409, body = ErrorBody),
        (status = 422, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn close_my_account(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<CloseAccountInput>,
) -> ApiResult<StatusCode> {
    rate_limit(&state, format!("account-close:user:{}", current.user.id))?;
    closure::close(
        &state.db,
        &state.secrets,
        current.user.id,
        &input,
        &current.ctx,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The organisation's recent data exports (owners only).
#[utoipa::path(get, operation_id = "organizations_exports", path = "/v1/organizations/{organization_id}/exports", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Vec<DataExport>>), (status = 403, body = ErrorBody)))]
pub async fn org_exports(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Vec<DataExport>>>> {
    let access = org_access(&state, &current, organization_id).await?;
    Ok(Data::new(
        exports::list_organization(&state.db, &access).await?,
    ))
}

/// Ask for a ZIP of the organisation's data (owners only): payments, refunds,
/// payouts, invoices, members, projects and the audit log.
#[utoipa::path(post, operation_id = "organizations_request_export", path = "/v1/organizations/{organization_id}/exports", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 201, body = Data<DataExport>), (status = 403, body = ErrorBody), (status = 409, body = ErrorBody)))]
pub async fn request_org_export(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<(StatusCode, Json<Data<DataExport>>)> {
    let access = org_access(&state, &current, organization_id).await?;
    let export = exports::request_organization(&state.db, &access, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(export)))
}

/// Download a ready organisation export (owners only).
#[utoipa::path(get, operation_id = "organizations_download_export", path = "/v1/organizations/{organization_id}/exports/{export_id}/download", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("export_id" = Uuid, Path)),
    responses((status = 200, content_type = "application/zip", body = Vec<u8>), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn download_org_export(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, export_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<ZipResponse> {
    let access = org_access(&state, &current, organization_id).await?;
    Ok(zip_response(
        exports::download_organization(&state.db, &access, export_id, &current.ctx).await?,
    ))
}

/// What still stops the organisation from closing (owners only).
#[utoipa::path(get, operation_id = "organizations_closure_check", path = "/v1/organizations/{organization_id}/close", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<ClosureCheck>), (status = 403, body = ErrorBody)))]
pub async fn org_closure_check(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<ClosureCheck>>> {
    let access = org_access(&state, &current, organization_id).await?;
    Ok(Data::new(org_closure::check(&state.db, &access).await?))
}

/// Close the organisation (owners only). Records are kept; the dashboard,
/// payment links and API keys stop working.
#[utoipa::path(post, operation_id = "organizations_close", path = "/v1/organizations/{organization_id}/close", tag = "organizations",
    security(("session" = [])), params(("organization_id" = Uuid, Path)), request_body = CloseOrganizationInput,
    responses((status = 204), (status = 403, body = ErrorBody), (status = 409, body = ErrorBody),
        (status = 422, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn close_org(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Json(input): Json<CloseOrganizationInput>,
) -> ApiResult<StatusCode> {
    rate_limit(&state, format!("org-close:user:{}", current.user.id))?;
    let access = org_access(&state, &current, organization_id).await?;
    org_closure::close(&state.db, &access, &input, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}
