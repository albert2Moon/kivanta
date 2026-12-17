//! Platform administration. Authorised by platform roles only; organization
//! roles never grant access here.

use axum::extract::State;
use kivanta_access::PlatformPermission;
use kivanta_identity::User;
use kivanta_organizations::OrganizationAdminView;
use kivanta_outbox::OutboxStats;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Query},
    routes::{Data, PageQuery},
    state::AppState,
};

#[utoipa::path(get, operation_id = "admin_organizations", path = "/v1/admin/organizations", tag = "admin", security(("session" = [])),
    params(PageQuery),
    responses((status = 200, body = Data<Vec<OrganizationAdminView>>), (status = 404, body = ErrorBody)))]
pub async fn organizations(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(page): Query<PageQuery>,
) -> ApiResult<Json<Data<Vec<OrganizationAdminView>>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::OrganizationsRead,
    )
    .await?;
    Ok(Data::new(
        kivanta_organizations::admin_list(&state.db, page.limit(), page.offset()).await?,
    ))
}

#[utoipa::path(get, operation_id = "admin_users", path = "/v1/admin/users", tag = "admin", security(("session" = [])),
    params(PageQuery),
    responses((status = 200, body = Data<Vec<User>>), (status = 404, body = ErrorBody)))]
pub async fn users(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(page): Query<PageQuery>,
) -> ApiResult<Json<Data<Vec<User>>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::UsersRead,
    )
    .await?;
    Ok(Data::new(
        kivanta_identity::users::list_all(&state.db, page.limit(), page.offset()).await?,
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
