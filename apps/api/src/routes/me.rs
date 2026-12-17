use axum::extract::State;
use kivanta_access::PlatformAccess;
use kivanta_identity::User;
use kivanta_organizations::{Organization, onboarding::OnboardingRecord};
use serde::Serialize;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json},
    routes::Data,
    state::AppState,
};

#[derive(Serialize, utoipa::ToSchema)]
pub struct MembershipSummary {
    pub organization: Organization,
    pub role: String,
    /// Effective permissions in this organization, computed by the server.
    pub permissions: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct MeResponse {
    pub user: User,
    pub memberships: Vec<MembershipSummary>,
    /// Platform (staff) roles. Empty for ordinary users.
    pub platform: PlatformAccess,
    pub onboarding: Option<OnboardingRecord>,
}

/// The signed-in user, their organizations and effective permissions.
///
/// Clients may use this to shape navigation, but the server re-authorizes every
/// request regardless.
#[utoipa::path(get, operation_id = "me", path = "/v1/me", tag = "identity", security(("session" = [])),
    responses((status = 200, body = Data<MeResponse>), (status = 401, body = ErrorBody)))]
pub async fn me(
    State(state): State<AppState>,
    current: CurrentUser,
) -> ApiResult<Json<Data<MeResponse>>> {
    let user_id = current.user.id;
    let organizations = kivanta_organizations::list_for_user(&state.db, user_id).await?;
    let mut memberships = Vec::with_capacity(organizations.len());
    for membership in organizations {
        let permissions =
            kivanta_access::load_membership(&state.db, user_id, membership.organization.id)
                .await?
                .map(|access| access.permissions.into_iter().collect())
                .unwrap_or_default();
        memberships.push(MembershipSummary {
            organization: membership.organization,
            role: membership.role,
            permissions,
        });
    }
    let platform = kivanta_access::load_platform_access(&state.db, user_id).await?;
    let onboarding = kivanta_organizations::onboarding::current(&state.db, user_id).await?;
    Ok(Data::new(MeResponse {
        user: current.user,
        memberships,
        platform,
        onboarding,
    }))
}
