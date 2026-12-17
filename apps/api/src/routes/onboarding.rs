use axum::extract::State;
use kivanta_organizations::onboarding::{
    self, OnboardingCompletion, OnboardingRecord, SaveOnboardingInput,
};

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json},
    routes::Data,
    state::AppState,
};

/// Current onboarding progress (null when the user has not started).
#[utoipa::path(get, operation_id = "onboarding_get", path = "/v1/onboarding", tag = "onboarding", security(("session" = [])),
    responses((status = 200, body = Data<Option<OnboardingRecord>>), (status = 401, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<Option<OnboardingRecord>>>> {
    Ok(Data::new(
        onboarding::current(&state.db, current.user.id).await?,
    ))
}

/// Save onboarding draft progress.
#[utoipa::path(put, operation_id = "onboarding_save", path = "/v1/onboarding", tag = "onboarding", security(("session" = [])),
    request_body = SaveOnboardingInput,
    responses((status = 200, body = Data<OnboardingRecord>), (status = 422, body = ErrorBody)))]
pub async fn save(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<SaveOnboardingInput>,
) -> ApiResult<Json<Data<OnboardingRecord>>> {
    Ok(Data::new(
        onboarding::save(&state.db, current.user.id, input).await?,
    ))
}

/// Validate the saved draft and create the organization (and first project for
/// developers) atomically. Never marks the organization as verified.
#[utoipa::path(post, operation_id = "onboarding_complete", path = "/v1/onboarding/complete", tag = "onboarding", security(("session" = [])),
    responses(
        (status = 200, body = Data<OnboardingCompletion>),
        (status = 409, body = ErrorBody, description = "No onboarding in progress"),
        (status = 422, body = ErrorBody),
    ))]
pub async fn complete(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<OnboardingCompletion>>> {
    Ok(Data::new(
        onboarding::complete(&state.db, current.user.id, &current.ctx).await?,
    ))
}
