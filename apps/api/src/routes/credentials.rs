use kivanta_projects::api_keys::ApiKeyPrincipal;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{ApiKeyAuth, Json},
    routes::Data,
};

/// Describe the API key used for this request (project, environment). Lets
/// integrators verify their credentials without side effects.
#[utoipa::path(get, operation_id = "credentials_introspect", path = "/v1/credentials/introspect", tag = "api-keys", security(("api_key" = [])),
    responses((status = 200, body = Data<ApiKeyPrincipal>), (status = 401, body = ErrorBody)))]
pub async fn introspect(
    ApiKeyAuth(principal): ApiKeyAuth,
) -> ApiResult<Json<Data<ApiKeyPrincipal>>> {
    Ok(Data::new(principal))
}
