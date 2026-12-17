//! Verification: the organisation's side (documents, submission) and the
//! platform reviewers' side (queue, documents, decisions).

use axum::{
    body::Body,
    extract::{Multipart, State},
    http::{
        HeaderValue, StatusCode,
        header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE},
    },
    response::Response,
};
use kivanta_access::{Permission, PlatformPermission};
use kivanta_core::Error;
use kivanta_organizations::verification::{
    self, DecisionInput, DocumentKind, QueueFilter, Upload, Verification, VerificationDocument,
    VerificationQueueItem, VerificationReview,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    error::{ApiResult, ErrorBody},
    extract::{CurrentUser, Json, Path, Query},
    routes::Data,
    state::AppState,
};

/// The organisation's verification and which documents are still needed.
#[utoipa::path(get, operation_id = "verification_get", path = "/v1/organizations/{organization_id}/verification", tag = "verification",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Verification>), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Verification>>> {
    let access = kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        Permission::OrganizationRead,
    )
    .await?;
    Ok(Data::new(verification::get(&state.db, &access).await?))
}

/// Upload a document (multipart form: `kind`, then `file`). PDF, JPG or PNG up to 10 MB.
/// Replaces the current document of the same kind.
#[utoipa::path(post, operation_id = "verification_upload_document", path = "/v1/organizations/{organization_id}/verification/documents", tag = "verification",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    request_body(content_type = "multipart/form-data", description = "Fields: `kind` (document kind) and `file`."),
    responses(
        (status = 201, body = Data<VerificationDocument>),
        (status = 409, body = ErrorBody, description = "Verification is under review or approved"),
        (status = 422, body = ErrorBody),
        (status = 403, body = ErrorBody), (status = 404, body = ErrorBody),
    ))]
pub async fn upload(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
    mut multipart: Multipart,
) -> ApiResult<(StatusCode, Json<Data<VerificationDocument>>)> {
    let access = kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        Permission::VerificationSubmit,
    )
    .await?;
    let mut kind: Option<DocumentKind> = None;
    let mut file: Option<(String, Vec<u8>)> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| Error::validation("file", "the upload couldn't be read"))?
    {
        match field.name() {
            Some("kind") => {
                let text = field
                    .text()
                    .await
                    .map_err(|_| Error::validation("kind", "is required"))?;
                kind = Some(
                    text.parse()
                        .map_err(|_| Error::validation("kind", "isn't a known document"))?,
                );
            }
            Some("file") => {
                let name = field.file_name().unwrap_or("document").to_owned();
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| Error::validation("file", "files can be up to 10 MB"))?;
                file = Some((name, bytes.to_vec()));
            }
            _ => {}
        }
    }
    let kind = kind.ok_or_else(|| Error::validation("kind", "is required"))?;
    let (file_name, bytes) = file.ok_or_else(|| Error::validation("file", "is required"))?;
    let document = verification::upload(
        &state.db,
        state.store.as_ref(),
        &access,
        Upload {
            kind,
            file_name: &file_name,
            bytes: &bytes,
        },
        &current.ctx,
    )
    .await?;
    Ok((StatusCode::CREATED, Data::new(document)))
}

#[utoipa::path(delete, operation_id = "verification_remove_document", path = "/v1/organizations/{organization_id}/verification/documents/{document_id}", tag = "verification",
    security(("session" = [])), params(("organization_id" = Uuid, Path), ("document_id" = Uuid, Path)),
    responses((status = 204), (status = 409, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn remove_document(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((organization_id, document_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let access = kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        Permission::VerificationSubmit,
    )
    .await?;
    verification::remove_document(&state.db, &access, document_id, &current.ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Submit for review once every required document is uploaded.
#[utoipa::path(post, operation_id = "verification_submit", path = "/v1/organizations/{organization_id}/verification/submit", tag = "verification",
    security(("session" = [])), params(("organization_id" = Uuid, Path)),
    responses((status = 200, body = Data<Verification>), (status = 409, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn submit(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(organization_id): Path<Uuid>,
) -> ApiResult<Json<Data<Verification>>> {
    let access = kivanta_access::require_org_permission(
        &state.db,
        current.user.id,
        organization_id,
        Permission::VerificationSubmit,
    )
    .await?;
    Ok(Data::new(
        verification::submit(&state.db, &access, &current.ctx).await?,
    ))
}

/* ---------------------------------------------------------------- reviewers */

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct QueueQuery {
    /// `waiting` (default), `approved` or `rejected`.
    #[param(inline)]
    pub status: Option<QueueFilter>,
}

#[utoipa::path(get, operation_id = "admin_verification_queue", path = "/v1/admin/verifications", tag = "admin",
    security(("session" = [])), params(QueueQuery),
    responses((status = 200, body = Data<Vec<VerificationQueueItem>>), (status = 404, body = ErrorBody)))]
pub async fn queue(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(query): Query<QueueQuery>,
) -> ApiResult<Json<Data<Vec<VerificationQueueItem>>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::OrganizationsRead,
    )
    .await?;
    Ok(Data::new(
        verification::queue(&state.db, query.status.unwrap_or(QueueFilter::Waiting)).await?,
    ))
}

#[utoipa::path(get, operation_id = "admin_verification_detail", path = "/v1/admin/verifications/{verification_id}", tag = "admin",
    security(("session" = [])), params(("verification_id" = Uuid, Path)),
    responses((status = 200, body = Data<VerificationReview>), (status = 404, body = ErrorBody)))]
pub async fn detail(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Data<VerificationReview>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::OrganizationsRead,
    )
    .await?;
    Ok(Data::new(verification::review_detail(&state.db, id).await?))
}

/// Download a submitted document. Every view is recorded in the audit log.
#[utoipa::path(get, operation_id = "admin_verification_document", path = "/v1/admin/verifications/{verification_id}/documents/{document_id}", tag = "admin",
    security(("session" = [])), params(("verification_id" = Uuid, Path), ("document_id" = Uuid, Path)),
    responses((status = 200, description = "The file (PDF, JPEG or PNG)"), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn document(
    State(state): State<AppState>,
    current: CurrentUser,
    Path((id, document_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Response> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::VerificationReview,
    )
    .await?;
    let file = verification::open_document(
        &state.db,
        state.store.as_ref(),
        current.user.id,
        id,
        document_id,
        &current.ctx,
    )
    .await?;
    let ascii_name: String = file
        .file_name
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .filter(|c| *c != '"')
        .collect();
    let mut response = Response::new(Body::from(file.bytes));
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_str(&file.content_type).map_err(Error::internal)?,
    );
    headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("inline; filename=\"{ascii_name}\""))
            .map_err(Error::internal)?,
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    Ok(response)
}

/// Approve or reject. A rejection needs a reason, which the organisation sees.
#[utoipa::path(post, operation_id = "admin_verification_decide", path = "/v1/admin/verifications/{verification_id}/decision", tag = "admin",
    security(("session" = [])), params(("verification_id" = Uuid, Path)), request_body = DecisionInput,
    responses(
        (status = 200, body = Data<VerificationQueueItem>),
        (status = 403, body = ErrorBody, description = "Reviewers can't decide on their own organisation"),
        (status = 409, body = ErrorBody), (status = 422, body = ErrorBody), (status = 404, body = ErrorBody),
    ))]
pub async fn decide(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<Uuid>,
    Json(input): Json<DecisionInput>,
) -> ApiResult<Json<Data<VerificationQueueItem>>> {
    kivanta_access::require_platform_permission(
        &state.db,
        current.user.id,
        PlatformPermission::VerificationReview,
    )
    .await?;
    Ok(Data::new(
        verification::decide(&state.db, current.user.id, id, input, &current.ctx).await?,
    ))
}
