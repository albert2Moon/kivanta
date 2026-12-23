use std::time::Duration;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::{
        HeaderName, HeaderValue, Method, StatusCode,
        header::{AUTHORIZATION, CONTENT_TYPE, COOKIE},
    },
    response::{Html, IntoResponse},
    routing::{delete, get, patch, post, put},
};
use tower::ServiceBuilder;
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    sensitive_headers::SetSensitiveRequestHeadersLayer,
    set_header::SetResponseHeaderLayer,
    timeout::TimeoutLayer,
    trace::TraceLayer,
};

use crate::{
    error::ApiError,
    openapi,
    routes::{
        admin, auth, billing, business_payments, casework, contact, control, credentials, data,
        health, invitations, me, notifications, onboarding, organizations, payments, payouts,
        projects, verification,
    },
    state::AppState,
};

pub const REQUEST_ID: &str = "x-request-id";
const MAX_BODY_BYTES: usize = 1024 * 1024;

pub fn build_router(state: AppState) -> Router {
    let v1 = Router::new()
        .route("/openapi.json", get(openapi_json))
        .route("/auth/register", post(auth::register))
        .route("/auth/login", post(auth::login))
        .route("/auth/login/mfa", post(auth::login_mfa))
        .route("/me/mfa", get(auth::mfa_status))
        .route("/me/mfa/setup", post(auth::mfa_setup))
        .route("/me/mfa/enable", post(auth::mfa_enable))
        .route("/me/mfa/disable", post(auth::mfa_disable))
        .route("/me/mfa/recovery-codes", post(auth::mfa_recovery_codes))
        .route("/auth/logout", post(auth::logout))
        .route(
            "/auth/email-verification/request",
            post(auth::request_email_verification),
        )
        .route(
            "/auth/email-verification/confirm",
            post(auth::confirm_email),
        )
        .route(
            "/auth/password-reset/request",
            post(auth::request_password_reset),
        )
        .route(
            "/auth/password-reset/confirm",
            post(auth::confirm_password_reset),
        )
        .route("/me", get(me::me).patch(me::update_profile))
        .route("/me/password", post(me::change_password))
        .route(
            "/me/email-change",
            get(me::email_change_status)
                .post(me::request_email_change)
                .delete(me::cancel_email_change),
        )
        .route(
            "/auth/email-change/confirm",
            post(auth::confirm_email_change),
        )
        .route("/auth/email-change/cancel", post(auth::cancel_email_change))
        .route(
            "/me/notifications",
            get(me::notifications).put(me::set_notification),
        )
        .route(
            "/me/exports",
            get(data::my_exports).post(data::request_my_export),
        )
        .route(
            "/me/exports/{export_id}/download",
            get(data::download_my_export),
        )
        .route("/me/close", post(data::close_my_account))
        .route(
            "/organizations/{organization_id}/exports",
            get(data::org_exports).post(data::request_org_export),
        )
        .route(
            "/organizations/{organization_id}/exports/{export_id}/download",
            get(data::download_org_export),
        )
        .route(
            "/organizations/{organization_id}/close",
            get(data::org_closure_check).post(data::close_org),
        )
        .route("/me/sessions", get(me::sessions))
        .route(
            "/me/sessions/revoke-others",
            post(me::revoke_other_sessions),
        )
        .route("/me/sessions/{session_id}/revoke", post(me::revoke_session))
        .route("/onboarding", get(onboarding::get).put(onboarding::save))
        .route("/onboarding/complete", post(onboarding::complete))
        .route("/organizations", get(organizations::list))
        .route(
            "/organizations/{organization_id}",
            get(organizations::get).patch(organizations::update_profile),
        )
        .route(
            "/organizations/{organization_id}/security",
            get(organizations::security).put(organizations::update_security),
        )
        .route(
            "/organizations/{organization_id}/members",
            get(organizations::members),
        )
        .route(
            "/organizations/{organization_id}/members/{user_id}",
            patch(organizations::change_member_role).delete(organizations::remove_member),
        )
        .route(
            "/organizations/{organization_id}/invitations",
            get(organizations::list_invitations).post(organizations::create_invitation),
        )
        .route(
            "/organizations/{organization_id}/invitations/{invitation_id}",
            delete(organizations::revoke_invitation),
        )
        .route(
            "/organizations/{organization_id}/invitations/{invitation_id}/resend",
            post(organizations::resend_invitation),
        )
        .route(
            "/organizations/{organization_id}/branches",
            get(organizations::list_branches).post(organizations::create_branch),
        )
        .route(
            "/organizations/{organization_id}/branches/{branch_id}",
            patch(organizations::update_branch),
        )
        .route(
            "/organizations/{organization_id}/branches/{branch_id}/status",
            post(organizations::set_branch_status),
        )
        .route("/invitations/preview", post(invitations::preview))
        .route("/invitations/accept", post(invitations::accept))
        .route(
            "/staff-invitations/preview",
            post(invitations::staff_preview),
        )
        .route("/staff-invitations/join", post(invitations::staff_join))
        .route("/staff-invitations/accept", post(invitations::staff_accept))
        .route(
            "/organizations/{organization_id}/verification",
            get(verification::get),
        )
        .route(
            "/organizations/{organization_id}/verification/documents",
            // Documents are the only large uploads: 10 MB files plus form overhead.
            post(verification::upload).layer(DefaultBodyLimit::max(11 * 1024 * 1024)),
        )
        .route(
            "/organizations/{organization_id}/verification/documents/{document_id}",
            delete(verification::remove_document),
        )
        .route(
            "/organizations/{organization_id}/verification/submit",
            post(verification::submit),
        )
        .route("/admin/verifications", get(verification::queue))
        .route(
            "/admin/verifications/{verification_id}",
            get(verification::detail),
        )
        .route(
            "/admin/verifications/{verification_id}/documents/{document_id}",
            get(verification::document),
        )
        .route(
            "/admin/verifications/{verification_id}/decision",
            post(verification::decide),
        )
        .route(
            "/organizations/{organization_id}/audit-logs",
            get(organizations::audit_logs),
        )
        .route("/projects", get(projects::list).post(projects::create))
        .route(
            "/projects/{project_id}",
            get(projects::get).patch(projects::update),
        )
        .route("/projects/{project_id}/status", post(projects::set_status))
        .route(
            "/projects/{project_id}/api-keys",
            get(projects::list_api_keys).post(projects::create_api_key),
        )
        .route(
            "/projects/{project_id}/api-keys/{key_id}",
            delete(projects::revoke_api_key),
        )
        .route("/credentials/introspect", get(credentials::introspect))
        .route("/payments", get(payments::list).post(payments::create))
        .route(
            "/organizations/{organization_id}/payments",
            get(business_payments::list_payments).post(business_payments::request_payment),
        )
        .route(
            "/organizations/{organization_id}/payments/{payment_id}",
            get(business_payments::get_payment),
        )
        .route(
            "/organizations/{organization_id}/payments/{payment_id}/refunds",
            post(business_payments::refund_payment),
        )
        .route(
            "/organizations/{organization_id}/refunds",
            get(business_payments::list_refunds),
        )
        .route(
            "/organizations/{organization_id}/refunds/{refund_id}/decision",
            post(business_payments::decide_refund),
        )
        .route(
            "/organizations/{organization_id}/payment-summary",
            get(business_payments::summary),
        )
        .route(
            "/organizations/{organization_id}/payment-links",
            get(business_payments::list_links).post(business_payments::create_link),
        )
        .route(
            "/organizations/{organization_id}/payment-links/{link_id}/status",
            post(business_payments::set_link_status),
        )
        .route(
            "/organizations/{organization_id}/branches/{branch_id}/qr-link",
            post(business_payments::branch_qr),
        )
        .route(
            "/organizations/{organization_id}/invoices",
            get(business_payments::list_invoices).post(business_payments::create_invoice),
        )
        .route(
            "/organizations/{organization_id}/invoices/{invoice_id}",
            get(business_payments::get_invoice),
        )
        .route(
            "/organizations/{organization_id}/invoices/{invoice_id}/void",
            post(business_payments::void_invoice),
        )
        .route(
            "/organizations/{organization_id}/invoices/{invoice_id}/late-payment",
            post(business_payments::decide_late_payment),
        )
        .route(
            "/organizations/{organization_id}/invoices/{invoice_id}/reminders",
            get(business_payments::invoice_reminders)
                .post(business_payments::send_invoice_reminder),
        )
        .route(
            "/organizations/{organization_id}/reports/daily",
            get(business_payments::daily_report),
        )
        .route(
            "/organizations/{organization_id}/reports/transactions.csv",
            get(business_payments::transactions_csv),
        )
        .route("/public/pricing", get(billing::public_pricing))
        .route("/public/contact", post(contact::submit))
        .route(
            "/public/payment-links/{slug}",
            get(business_payments::public_link),
        )
        .route(
            "/public/payment-links/{slug}/payments",
            post(business_payments::public_pay),
        )
        .route(
            "/public/payment-links/{slug}/payments/{payment_id}",
            get(business_payments::public_status),
        )
        .route("/messages", post(notifications::api_send))
        .route(
            "/projects/{project_id}/request-logs",
            get(projects::request_logs),
        )
        .route(
            "/organizations/{organization_id}/usage",
            get(projects::usage),
        )
        .route("/messages/{message_id}", get(notifications::api_get))
        .route(
            "/organizations/{organization_id}/credits",
            get(notifications::overview),
        )
        .route(
            "/organizations/{organization_id}/credits/transactions",
            get(notifications::history),
        )
        .route(
            "/organizations/{organization_id}/credits/purchases",
            get(notifications::purchases).post(notifications::buy),
        )
        .route(
            "/organizations/{organization_id}/credits/purchases/{purchase_id}",
            get(notifications::purchase),
        )
        .route(
            "/organizations/{organization_id}/messages",
            get(notifications::list).post(notifications::send),
        )
        .route(
            "/organizations/{organization_id}/messages/{message_id}",
            get(notifications::detail),
        )
        .route(
            "/organizations/{organization_id}/notification-settings",
            get(notifications::get_settings).put(notifications::update_settings),
        )
        .route(
            "/organizations/{organization_id}/message-templates",
            get(notifications::list_templates).post(notifications::create_template),
        )
        .route(
            "/organizations/{organization_id}/message-templates/{template_id}",
            put(notifications::update_template).delete(notifications::delete_template),
        )
        .route(
            "/organizations/{organization_id}/message-previews",
            post(notifications::preview_message),
        )
        .route(
            "/organizations/{organization_id}/project-credits",
            get(notifications::list_project_credits),
        )
        .route(
            "/organizations/{organization_id}/projects/{project_id}/credits",
            post(notifications::move_project_credits),
        )
        .route(
            "/organizations/{organization_id}/projects/{project_id}/credits/{kind}",
            delete(notifications::close_project_credits),
        )
        .route(
            "/provider-callbacks/africastalking/sms",
            post(notifications::africastalking_report),
        )
        .route("/payments/{payment_id}", get(payments::get))
        .route(
            "/payments/{payment_id}/refunds",
            get(payments::refunds_list).post(payments::refund),
        )
        .route(
            "/provider-callbacks/{provider}",
            post(payments::provider_callback),
        )
        .route(
            "/projects/{project_id}/payments",
            get(payments::project_payments),
        )
        .route(
            "/projects/{project_id}/payments/{payment_id}",
            get(payments::project_payment),
        )
        .route(
            "/projects/{project_id}/webhook-endpoints",
            get(payments::list_endpoints).post(payments::create_endpoint),
        )
        .route(
            "/projects/{project_id}/webhook-endpoints/{endpoint_id}/status",
            post(payments::set_endpoint_status),
        )
        .route(
            "/projects/{project_id}/webhook-endpoints/{endpoint_id}/rotate-secret",
            post(payments::rotate_endpoint_secret),
        )
        .route(
            "/projects/{project_id}/webhook-endpoints/{endpoint_id}/deliveries",
            get(payments::list_deliveries),
        )
        .route("/admin/organizations", get(admin::organizations))
        .route("/admin/users", get(admin::users))
        .route("/admin/system/outbox", get(admin::outbox))
        .route(
            "/admin/organizations/{organization_id}",
            get(admin::organization_detail),
        )
        .route(
            "/admin/organizations/{organization_id}/suspension",
            post(admin::organization_suspension),
        )
        .route("/admin/users/{user_id}", get(admin::user_detail))
        .route(
            "/admin/users/{user_id}/suspension",
            post(admin::user_suspension),
        )
        .route(
            "/admin/users/{user_id}/sessions/revoke",
            post(admin::user_revoke_sessions),
        )
        .route("/admin/projects", get(admin::projects))
        .route(
            "/admin/projects/{project_id}/live-access",
            post(admin::project_live_access),
        )
        .route("/admin/staff", get(admin::staff).post(admin::grant_staff))
        .route(
            "/admin/staff/invitations",
            get(admin::staff_invitations).post(admin::invite_staff),
        )
        .route(
            "/admin/staff/invitations/{invitation_id}",
            delete(admin::revoke_staff_invitation),
        )
        .route(
            "/admin/staff/invitations/{invitation_id}/resend",
            post(admin::resend_staff_invitation),
        )
        .route("/admin/contact-requests", get(contact::list))
        .route(
            "/admin/contact-requests/open-count",
            get(contact::open_count),
        )
        .route(
            "/admin/contact-requests/mark-handled",
            post(contact::mark_handled),
        )
        .route("/admin/staff/{user_id}/{role}", delete(admin::revoke_staff))
        .route(
            "/admin/staff/{user_id}/alert-phone",
            put(admin::set_staff_alert_phone),
        )
        .route("/admin/audit-logs", get(admin::audit_logs))
        .route("/admin/billing", get(billing::control_overview))
        .route(
            "/organizations/{organization_id}/settlement",
            get(payouts::overview),
        )
        .route(
            "/organizations/{organization_id}/payout-account",
            get(payouts::get_account).put(payouts::set_account),
        )
        .route(
            "/organizations/{organization_id}/payout-account/pending",
            delete(payouts::cancel_change),
        )
        .route(
            "/organizations/{organization_id}/payouts",
            get(payouts::list).post(payouts::request),
        )
        .route(
            "/admin/billing/invoices/{invoice_id}/void",
            post(billing::control_void),
        )
        .route(
            "/organizations/{organization_id}/billing",
            get(billing::overview),
        )
        .route(
            "/organizations/{organization_id}/billing/subscription",
            put(billing::choose_plan).delete(billing::cancel),
        )
        .route(
            "/organizations/{organization_id}/billing/quote",
            get(billing::quote),
        )
        .route(
            "/organizations/{organization_id}/billing/upgrade",
            delete(billing::cancel_upgrade),
        )
        .route(
            "/organizations/{organization_id}/billing/invoices/{invoice_id}",
            get(billing::invoice),
        )
        .route(
            "/organizations/{organization_id}/billing/invoices/{invoice_id}/pay",
            post(billing::pay),
        )
        .route("/admin/providers", get(control::providers))
        .route(
            "/admin/providers/{provider}/{environment}/credentials",
            put(control::save_provider_credentials).delete(control::remove_provider_credentials),
        )
        .route(
            "/admin/providers/{provider}/{environment}/check",
            post(control::check_provider_connection),
        )
        .route("/admin/payments", get(control::payments))
        .route("/admin/payments/{payment_id}", get(control::payment))
        .route(
            "/admin/payments/{payment_id}/recheck",
            post(control::recheck),
        )
        .route("/admin/webhooks/endpoints", get(control::webhook_endpoints))
        .route(
            "/admin/webhooks/failed-deliveries",
            get(control::failed_deliveries),
        )
        .route(
            "/admin/webhooks/deliveries/{delivery_id}/redeliver",
            post(control::redeliver),
        )
        .route("/admin/notifications", get(control::notifications))
        .route(
            "/admin/message-templates",
            get(control::message_templates).post(control::create_message_template),
        )
        .route("/admin/message-previews", post(control::preview_message))
        .route("/admin/credit-bundles", post(control::create_bundle))
        .route("/admin/credit-bundles/{code}", put(control::update_bundle))
        .route(
            "/admin/message-templates/{template_id}",
            put(control::update_message_template).delete(control::delete_message_template),
        )
        .route("/admin/credits", get(control::credits))
        .route("/admin/risk", get(control::risk))
        .route("/admin/cases", get(casework::list).post(casework::open))
        .route(
            "/admin/cases/{case_id}",
            get(casework::detail).patch(casework::update),
        )
        .route("/admin/work/mine", get(casework::mine))
        .route("/admin/work/assignees", get(casework::assignees))
        .route("/admin/work/{target_type}", get(casework::summaries))
        .route("/admin/work/{target_type}/{target_id}", get(casework::item))
        .route(
            "/admin/work/{target_type}/{target_id}/assignee",
            put(casework::assign),
        )
        .route(
            "/admin/work/{target_type}/{target_id}/notes",
            post(casework::note),
        )
        .route("/admin/risk/{flag_id}/review", post(control::risk_review))
        .route(
            "/admin/organizations/{organization_id}/payouts/pause",
            post(control::payouts_pause),
        )
        .route(
            "/admin/organizations/{organization_id}/payouts/resume",
            post(control::payouts_resume),
        )
        .route(
            "/admin/organizations/{organization_id}/plan",
            get(control::organization_plan).put(control::organization_plan_change),
        )
        .route(
            "/admin/organizations/{organization_id}/plan/overrides",
            put(control::organization_plan_overrides),
        )
        .route(
            "/admin/organizations/{organization_id}/plan/addons/{addon_code}",
            put(control::organization_addon),
        )
        .route(
            "/admin/organizations/{organization_id}/hold",
            put(control::organization_hold),
        )
        .route("/admin/reconciliation", get(control::reconciliation))
        .route("/admin/payouts", get(control::payouts))
        .route("/admin/refunds", get(control::refunds))
        .route(
            "/admin/refunds/{refund_id}/recheck",
            post(control::refund_recheck),
        )
        .route(
            "/admin/refunds/{refund_id}/resolve",
            post(control::refund_resolve),
        )
        .route(
            "/admin/payouts/{payout_id}/recheck",
            post(control::payout_recheck),
        )
        .route(
            "/admin/payouts/{payout_id}/resolve",
            post(control::payout_resolve),
        )
        .route(
            "/admin/reconciliation/{environment}/run",
            post(control::reconciliation_run),
        )
        .route(
            "/admin/reconciliation/{environment}/resume",
            post(control::reconciliation_resume),
        )
        .route("/admin/system/dead-events", get(admin::dead_events))
        .route(
            "/admin/system/dead-events/{event_id}/retry",
            post(admin::retry_event),
        )
        // After routing, so the route template is known; only API-key calls are kept.
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            crate::request_log::log_api_requests,
        ));

    let request_id = HeaderName::from_static(REQUEST_ID);
    let middleware = ServiceBuilder::new()
        .layer(SetSensitiveRequestHeadersLayer::new([AUTHORIZATION, COOKIE]))
        .layer(SetRequestIdLayer::new(request_id.clone(), MakeRequestUuid))
        .layer(TraceLayer::new_for_http().make_span_with(|req: &axum::http::Request<_>| {
            let id = req.headers().get(REQUEST_ID).and_then(|v| v.to_str().ok()).unwrap_or("-");
            tracing::info_span!("http", method = %req.method(), path = %req.uri().path(), request_id = %id)
        }))
        .layer(PropagateRequestIdLayer::new(request_id))
        .layer(cors(&state.config.cors_allowed_origins))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            state.config.request_timeout.max(Duration::from_secs(1)),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("referrer-policy"),
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("cache-control"),
            HeaderValue::from_static("no-store"),
        ));

    Router::new()
        .route("/health", get(health::health))
        .route("/ready", get(health::ready))
        .route("/docs", get(docs))
        .nest("/v1", v1)
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state)
        .layer(middleware)
}

fn cors(origins: &[String]) -> CorsLayer {
    let origins: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([
            AUTHORIZATION,
            CONTENT_TYPE,
            HeaderName::from_static("idempotency-key"),
        ])
        .expose_headers([HeaderName::from_static(REQUEST_ID)])
        .max_age(Duration::from_secs(600))
}

async fn openapi_json() -> impl IntoResponse {
    (
        [(CONTENT_TYPE, "application/json")],
        openapi::public_spec_json(),
    )
}

/// Interactive API reference for developers (Scalar, loaded from a pinned CDN
/// version). Shows the public specification only.
async fn docs() -> Html<&'static str> {
    Html(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Kivanta API reference</title></head>
<body><script id="api-reference" data-url="/v1/openapi.json"></script>
<script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference@1.25.0"></script></body></html>"#,
    )
}

async fn not_found() -> ApiError {
    ApiError(kivanta_core::Error::NotFound("route"))
}
