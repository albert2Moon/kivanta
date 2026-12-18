//! Settlement: what Kivanta holds for a payee and where it is paid out.
//! A business is one payee; a developer organisation has one per project
//! (`project_id`).

use axum::{extract::State, http::StatusCode};
use kivanta_access::{MembershipAccess, Permission};
use kivanta_core::Error;
use kivanta_payments::{
    payout_accounts::{self, PayoutAccounts, SetPayoutAccountInput},
    payouts::{self, Payout, PayoutsOverview, RequestPayoutInput},
    settlement::{self, SettlementOverview},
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
pub struct PayeeQuery {
    /// Required for developer organisations; leave out for a business.
    pub project_id: Option<Uuid>,
}

async fn access(
    state: &AppState,
    current: &CurrentUser,
    organization_id: Uuid,
    permission: Permission,
) -> Result<MembershipAccess, Error> {
    kivanta_access::require_org_permission(&state.db, current.user.id, organization_id, permission)
        .await
}

/// Balances (held, available, paid out, fees) and the collections behind them.
#[utoipa::path(get, operation_id = "settlement_overview", path = "/v1/organizations/{organization_id}/settlement", tag = "payouts",
    security(("session" = [])), params(("organization_id" = Uuid, Path), PayeeQuery),
    responses((status = 200, body = Data<SettlementOverview>), (status = 403, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn overview(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(q): Query<PayeeQuery>,
) -> ApiResult<Json<Data<SettlementOverview>>> {
    let access = access(&state, &current, organization_id, Permission::PayoutsRead).await?;
    Ok(Data::new(
        settlement::overview(&state.db, &access, q.project_id).await?,
    ))
}

#[utoipa::path(get, operation_id = "payout_account_get", path = "/v1/organizations/{organization_id}/payout-account", tag = "payouts",
    security(("session" = [])), params(("organization_id" = Uuid, Path), PayeeQuery),
    responses((status = 200, body = Data<PayoutAccounts>), (status = 403, body = ErrorBody)))]
pub async fn get_account(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(q): Query<PayeeQuery>,
) -> ApiResult<Json<Data<PayoutAccounts>>> {
    let access = access(&state, &current, organization_id, Permission::PayoutsRead).await?;
    Ok(Data::new(
        payout_accounts::get(&state.db, &access, q.project_id).await?,
    ))
}

/// Set the MTN MoMo payout number (owners). MTN confirms the number and its
/// registered name first. The first number applies at once; a change waits
/// 48 hours and every owner is emailed.
#[utoipa::path(put, operation_id = "payout_account_set", path = "/v1/organizations/{organization_id}/payout-account", tag = "payouts",
    security(("session" = [])), params(("organization_id" = Uuid, Path), PayeeQuery), request_body = SetPayoutAccountInput,
    responses((status = 200, body = Data<PayoutAccounts>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn set_account(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(q): Query<PayeeQuery>,
    Json(input): Json<SetPayoutAccountInput>,
) -> ApiResult<Json<Data<PayoutAccounts>>> {
    let access = access(&state, &current, organization_id, Permission::PayoutsManage).await?;
    Ok(Data::new(
        payout_accounts::set(
            &state.db,
            &state.providers.payments(),
            &access,
            q.project_id,
            input,
            &current.ctx,
        )
        .await?,
    ))
}

/// Cancel a payout number change that has not taken effect yet (owners).
#[utoipa::path(delete, operation_id = "payout_account_cancel_change", path = "/v1/organizations/{organization_id}/payout-account/pending", tag = "payouts",
    security(("session" = [])), params(("organization_id" = Uuid, Path), PayeeQuery),
    responses((status = 200, body = Data<PayoutAccounts>), (status = 404, body = ErrorBody)))]
pub async fn cancel_change(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(q): Query<PayeeQuery>,
) -> ApiResult<Json<Data<PayoutAccounts>>> {
    let access = access(&state, &current, organization_id, Permission::PayoutsManage).await?;
    Ok(Data::new(
        payout_accounts::cancel_pending(&state.db, &access, q.project_id, &current.ctx).await?,
    ))
}

/// Payouts for this payee, newest first, and whether payouts are paused.
#[utoipa::path(get, operation_id = "payouts_list", path = "/v1/organizations/{organization_id}/payouts", tag = "payouts",
    security(("session" = [])), params(("organization_id" = Uuid, Path), PayeeQuery),
    responses((status = 200, body = Data<PayoutsOverview>), (status = 403, body = ErrorBody)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(q): Query<PayeeQuery>,
) -> ApiResult<Json<Data<PayoutsOverview>>> {
    let access = access(&state, &current, organization_id, Permission::PayoutsRead).await?;
    Ok(Data::new(
        payouts::list(&state.db, &access, q.project_id).await?,
    ))
}

/// Ask for a payout now (owners): the whole available balance, or
/// `amount_minor`. MTN's transfer fee is taken from it.
#[utoipa::path(post, operation_id = "payouts_request", path = "/v1/organizations/{organization_id}/payouts", tag = "payouts",
    security(("session" = [])), params(("organization_id" = Uuid, Path), PayeeQuery), request_body = RequestPayoutInput,
    responses((status = 201, body = Data<Payout>), (status = 409, body = ErrorBody), (status = 422, body = ErrorBody), (status = 403, body = ErrorBody)))]
pub async fn request(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    Query(q): Query<PayeeQuery>,
    Json(input): Json<RequestPayoutInput>,
) -> ApiResult<(StatusCode, Json<Data<Payout>>)> {
    let access = access(&state, &current, organization_id, Permission::PayoutsManage).await?;
    let payout = payouts::request(&state.db, &access, q.project_id, input, &current.ctx).await?;
    Ok((StatusCode::CREATED, Data::new(payout)))
}
