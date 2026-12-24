use utoipa::{
    Modify, OpenApi,
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
};

use crate::routes;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Kivanta API",
        description = "Payment and business communication infrastructure. \
                       All successful responses are wrapped in `{ \"data\": ... }`; errors use \
                       `{ \"error\": { \"code\", \"message\", \"details\" } }`. Every response carries an \
                       `x-request-id` header.",
        license(name = "Proprietary"),
    ),
    paths(
        routes::health::health,
        routes::health::ready,
        routes::auth::register,
        routes::auth::login,
        routes::auth::login_mfa,
        routes::auth::mfa_status,
        routes::auth::mfa_setup,
        routes::auth::mfa_enable,
        routes::auth::mfa_disable,
        routes::auth::mfa_recovery_codes,
        routes::auth::logout,
        routes::auth::request_email_verification,
        routes::auth::confirm_email,
        routes::auth::request_password_reset,
        routes::auth::confirm_password_reset,
        routes::me::me,
        routes::me::update_profile,
        routes::me::change_password,
        routes::me::request_email_change,
        routes::me::email_change_status,
        routes::me::cancel_email_change,
        routes::auth::confirm_email_change,
        routes::auth::cancel_email_change,
        routes::me::notifications,
        routes::me::set_notification,
        routes::data::my_exports,
        routes::data::request_my_export,
        routes::data::download_my_export,
        routes::data::close_my_account,
        routes::data::org_exports,
        routes::data::request_org_export,
        routes::data::download_org_export,
        routes::data::org_closure_check,
        routes::data::close_org,
        routes::me::sessions,
        routes::me::revoke_session,
        routes::me::revoke_other_sessions,
        routes::onboarding::get,
        routes::onboarding::save,
        routes::onboarding::complete,
        routes::organizations::list,
        routes::organizations::get,
        routes::organizations::members,
        routes::organizations::audit_logs,
        routes::organizations::list_invitations,
        routes::organizations::create_invitation,
        routes::organizations::resend_invitation,
        routes::organizations::revoke_invitation,
        routes::organizations::change_member_role,
        routes::organizations::remove_member,
        routes::organizations::update_profile,
        routes::organizations::security,
        routes::organizations::update_security,
        routes::organizations::list_branches,
        routes::organizations::create_branch,
        routes::organizations::update_branch,
        routes::organizations::set_branch_status,
        routes::invitations::preview,
        routes::invitations::accept,
        routes::verification::get,
        routes::verification::upload,
        routes::verification::remove_document,
        routes::verification::submit,
        routes::verification::queue,
        routes::verification::detail,
        routes::verification::document,
        routes::verification::decide,
        routes::projects::list,
        routes::projects::create,
        routes::projects::get,
        routes::projects::update,
        routes::projects::set_status,
        routes::projects::list_api_keys,
        routes::projects::create_api_key,
        routes::projects::revoke_api_key,
        routes::business_payments::request_payment,
        routes::business_payments::list_payments,
        routes::business_payments::get_payment,
        routes::business_payments::refund_payment,
        routes::business_payments::list_refunds,
        routes::business_payments::decide_refund,
        routes::business_payments::summary,
        routes::business_payments::list_links,
        routes::business_payments::create_link,
        routes::business_payments::set_link_status,
        routes::business_payments::branch_qr,
        routes::business_payments::list_invoices,
        routes::business_payments::create_invoice,
        routes::business_payments::get_invoice,
        routes::business_payments::void_invoice,
        routes::business_payments::decide_late_payment,
        routes::business_payments::invoice_reminders,
        routes::business_payments::send_invoice_reminder,
        routes::business_payments::daily_report,
        routes::business_payments::transactions_csv,
        routes::business_payments::public_link,
        routes::business_payments::public_pay,
        routes::business_payments::public_status,
        routes::payouts::overview,
        routes::payouts::get_account,
        routes::payouts::set_account,
        routes::payouts::cancel_change,
        routes::payouts::list,
        routes::payouts::request,
        routes::billing::overview,
        routes::billing::public_pricing,
        routes::contact::submit,
        routes::contact::list,
        routes::contact::open_count,
        routes::contact::mark_handled,
        routes::billing::choose_plan,
        routes::billing::cancel,
        routes::billing::quote,
        routes::billing::cancel_upgrade,
        routes::billing::invoice,
        routes::billing::pay,
        routes::billing::control_overview,
        routes::billing::control_void,
        routes::control::providers,
        routes::control::save_provider_credentials,
        routes::control::remove_provider_credentials,
        routes::control::check_provider_connection,
        routes::control::payments,
        routes::control::payment,
        routes::control::recheck,
        routes::control::webhook_endpoints,
        routes::control::failed_deliveries,
        routes::control::redeliver,
        routes::control::notifications,
        routes::control::message_templates,
        routes::control::update_message_template,
        routes::control::delete_message_template,
        routes::control::create_message_template,
        routes::control::preview_message,
        routes::control::create_bundle,
        routes::control::update_bundle,
        routes::control::credits,
        routes::control::risk,
        routes::control::risk_review,
        routes::casework::list,
        routes::casework::open,
        routes::casework::detail,
        routes::casework::update,
        routes::casework::mine,
        routes::casework::assignees,
        routes::casework::summaries,
        routes::casework::item,
        routes::casework::assign,
        routes::casework::note,
        routes::control::payouts_pause,
        routes::control::organization_plan,
        routes::control::organization_plan_change,
        routes::control::organization_plan_overrides,
        routes::control::organization_addon,
        routes::control::organization_hold,
        routes::control::payouts_resume,
        routes::control::reconciliation,
        routes::control::reconciliation_run,
        routes::control::reconciliation_resume,
        routes::control::payouts,
        routes::control::payout_recheck,
        routes::control::payout_resolve,
        routes::control::refunds,
        routes::control::refund_recheck,
        routes::control::refund_resolve,
        routes::projects::request_logs,
        routes::projects::usage,
        routes::notifications::api_send,
        routes::notifications::api_get,
        routes::notifications::overview,
        routes::notifications::history,
        routes::notifications::buy,
        routes::notifications::purchases,
        routes::notifications::purchase,
        routes::notifications::list,
        routes::notifications::send,
        routes::notifications::detail,
        routes::notifications::get_settings,
        routes::notifications::update_settings,
        routes::notifications::list_templates,
        routes::notifications::create_template,
        routes::notifications::update_template,
        routes::notifications::delete_template,
        routes::notifications::preview_message,
        routes::notifications::list_project_credits,
        routes::notifications::move_project_credits,
        routes::notifications::close_project_credits,
        routes::notifications::africastalking_report,
        routes::payments::create,
        routes::payments::get,
        routes::payments::refund,
        routes::payments::refunds_list,
        routes::payments::list,
        routes::payments::provider_callback,
        routes::payments::project_payments,
        routes::payments::project_payment,
        routes::payments::list_endpoints,
        routes::payments::create_endpoint,
        routes::payments::set_endpoint_status,
        routes::payments::rotate_endpoint_secret,
        routes::payments::list_deliveries,
        routes::credentials::introspect,
        routes::admin::organizations,
        routes::admin::users,
        routes::admin::outbox,
        routes::admin::organization_detail,
        routes::admin::organization_suspension,
        routes::admin::user_detail,
        routes::admin::user_suspension,
        routes::admin::user_revoke_sessions,
        routes::admin::projects,
        routes::admin::project_live_access,
        routes::admin::staff,
        routes::admin::grant_staff,
        routes::admin::staff_invitations,
        routes::admin::invite_staff,
        routes::admin::resend_staff_invitation,
        routes::admin::revoke_staff_invitation,
        routes::invitations::staff_preview,
        routes::invitations::staff_join,
        routes::invitations::staff_accept,
        routes::admin::revoke_staff,
        routes::admin::set_staff_alert_phone,
        routes::admin::audit_logs,
        routes::admin::dead_events,
        routes::admin::retry_event,
    ),
    // Enums used only in query parameters are not collected automatically.
    components(schemas(
        kivanta_payments::contact::ContactStatus,
        kivanta_payments::casework::CaseView,
        kivanta_organizations::OrganizationListStatus,
        kivanta_payments::casework::AssigneeFilter,
        kivanta_payments::casework::WorkTarget,
    )),
    modifiers(&SecuritySchemes),
    tags(
        (name = "system", description = "Health and readiness"),
        (name = "auth", description = "Sessions for dashboard users"),
        (name = "identity", description = "The signed-in user"),
        (name = "onboarding", description = "Developer and business onboarding"),
        (name = "organizations", description = "Organizations (tenants) and members"),
        (name = "projects", description = "Projects owned by organizations"),
        (name = "api-keys", description = "Project secret keys"),
        (name = "payments", description = "Mobile money collections"),
        (name = "webhooks", description = "Signed payment event notifications"),
        (name = "business-payments", description = "Payments, links and QR codes for businesses"),
        (name = "public", description = "Public checkout for payment links (no authentication)"),
        (name = "notifications", description = "SMS and email messages, credit bundles and receipts"),
        (name = "billing", description = "Kivanta plans and invoices"),
        (name = "payouts", description = "Balances held by Kivanta and payout numbers"),
        (name = "verification", description = "Organisation verification (KYC/KYB)"),
        (name = "admin", description = "Platform administration (staff only)"),
    )
)]
pub struct ApiDoc;

struct SecuritySchemes;

impl Modify for SecuritySchemes {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "session",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .description(Some("Dashboard session token (`kvs_...`)"))
                    .build(),
            ),
        );
        components.add_security_scheme(
            "api_key",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .description(Some(
                        "Project secret key (`kv_test_...` or `kv_live_...`). Server-side only.",
                    ))
                    .build(),
            ),
        );
    }
}

/// The full specification: every route, including dashboard and staff-only
/// ones. Internal: used to generate the web app's typed client
/// (`kivanta-api openapi`), never served.
pub fn spec_json() -> String {
    ApiDoc::openapi()
        .to_pretty_json()
        .unwrap_or_else(|_| "{}".to_owned())
}

/// The routes developers call with a project secret key. Only these are
/// published; everything else (dashboard, staff, provider callbacks,
/// checkout) stays out of the public reference.
pub const PUBLIC_PATHS: &[&str] = &[
    "/v1/credentials/introspect",
    "/v1/payments",
    "/v1/payments/{payment_id}",
    "/v1/payments/{payment_id}/refunds",
    "/v1/messages",
    "/v1/messages/{message_id}",
];

/// The developer-facing specification served at `/v1/openapi.json` and `/docs`.
pub fn public_spec_json() -> String {
    serde_json::to_string_pretty(&public_spec()).unwrap_or_else(|_| "{}".to_owned())
}

fn public_spec() -> serde_json::Value {
    use serde_json::{Map, Value};

    let mut spec: Value = serde_json::to_value(ApiDoc::openapi()).unwrap_or(Value::Null);

    // Keep only the allowlisted paths.
    if let Some(paths) = spec.get_mut("paths").and_then(Value::as_object_mut) {
        paths.retain(|path, _| PUBLIC_PATHS.contains(&path.as_str()));
    }

    // Keep only the schemas those paths reach, following references transitively.
    fn collect_refs(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::String(r)) = map.get("$ref")
                    && let Some(name) = r.strip_prefix("#/components/schemas/")
                {
                    out.push(name.to_owned());
                }
                map.values().for_each(|v| collect_refs(v, out));
            }
            Value::Array(items) => items.iter().for_each(|v| collect_refs(v, out)),
            _ => {}
        }
    }
    let all_schemas = spec["components"]["schemas"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut pending = Vec::new();
    collect_refs(&spec["paths"], &mut pending);
    let mut kept = Map::new();
    while let Some(name) = pending.pop() {
        if kept.contains_key(&name) {
            continue;
        }
        if let Some(schema) = all_schemas.get(&name) {
            collect_refs(schema, &mut pending);
            kept.insert(name, schema.clone());
        }
    }
    spec["components"]["schemas"] = Value::Object(kept);

    // Developers authenticate with secret keys only.
    if let Some(schemes) = spec["components"]["securitySchemes"].as_object_mut() {
        schemes.retain(|name, _| name == "api_key");
    }

    // Keep only tags still used by an operation.
    let mut used_tags = Vec::new();
    for item in spec["paths"]
        .as_object()
        .into_iter()
        .flat_map(|p| p.values())
    {
        for op in item.as_object().into_iter().flat_map(|o| o.values()) {
            for tag in op["tags"].as_array().into_iter().flatten() {
                if let Some(t) = tag.as_str() {
                    used_tags.push(t.to_owned());
                }
            }
        }
    }
    if let Some(tags) = spec.get_mut("tags").and_then(Value::as_array_mut) {
        tags.retain(|t| {
            t["name"]
                .as_str()
                .is_some_and(|n| used_tags.iter().any(|u| u == n))
        });
    }

    spec["info"]["description"] = Value::String(
        "Accept MTN Mobile Money and Airtel Money and send SMS and email from your server. \
         Authenticate with a project secret key (`kv_test_...` for test mode, `kv_live_...` for \
         live). All successful responses are wrapped in `{ \"data\": ... }`; errors use \
         `{ \"error\": { \"code\", \"message\", \"details\" } }`. Every response carries an \
         `x-request-id` header."
            .to_owned(),
    );
    spec
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn spec() -> serde_json::Value {
        serde_json::from_str(&spec_json()).expect("valid JSON")
    }

    #[test]
    fn public_spec_only_lists_developer_routes() {
        let public: serde_json::Value =
            serde_json::from_str(&public_spec_json()).expect("valid JSON");
        let paths: Vec<&String> = public["paths"].as_object().expect("paths").keys().collect();
        assert_eq!(
            paths.len(),
            PUBLIC_PATHS.len(),
            "every public path exists: {paths:?}"
        );
        for path in paths {
            assert!(
                PUBLIC_PATHS.contains(&path.as_str()),
                "{path} must not be public"
            );
            assert!(!path.contains("admin"), "{path}");
        }
        let schemes = public["components"]["securitySchemes"]
            .as_object()
            .expect("schemes");
        assert_eq!(schemes.keys().collect::<Vec<_>>(), vec!["api_key"]);
        // Every operation is authenticated with a secret key.
        for item in public["paths"].as_object().expect("paths").values() {
            for op in item.as_object().expect("path item").values() {
                assert!(op["security"].to_string().contains("api_key"), "{op}");
            }
        }
        // No dangling references after pruning.
        let text = public.to_string();
        for (name, _) in public["components"]["schemas"]
            .as_object()
            .expect("schemas")
        {
            assert!(
                text.contains(&format!("#/components/schemas/{name}")),
                "unused {name}"
            );
        }
        let schemas = public["components"]["schemas"]
            .as_object()
            .expect("schemas");
        let mut start = 0;
        while let Some(i) = text[start..].find("#/components/schemas/") {
            let rest = &text[start + i + 21..];
            let name: String = rest.chars().take_while(|c| *c != '"').collect();
            assert!(schemas.contains_key(&name), "dangling {name}");
            start += i + 21;
        }
    }

    #[test]
    fn operation_ids_are_unique() {
        // Generated clients key operations by id; duplicates silently merge types.
        let spec = spec();
        let mut seen = HashSet::new();
        for item in spec["paths"].as_object().expect("paths").values() {
            for op in item.as_object().expect("path item").values() {
                let id = op["operationId"].as_str().expect("operationId").to_owned();
                assert!(seen.insert(id.clone()), "duplicate operationId {id}");
            }
        }
    }

    #[test]
    fn every_schema_reference_resolves() {
        // Generated clients fail on dangling $refs (e.g. enums used only in query params).
        fn walk(value: &serde_json::Value, refs: &mut Vec<String>) {
            match value {
                serde_json::Value::Object(map) => {
                    if let Some(serde_json::Value::String(r)) = map.get("$ref") {
                        refs.push(r.clone());
                    }
                    map.values().for_each(|v| walk(v, refs));
                }
                serde_json::Value::Array(items) => items.iter().for_each(|v| walk(v, refs)),
                _ => {}
            }
        }
        let spec = spec();
        let mut refs = Vec::new();
        walk(&spec, &mut refs);
        for r in refs {
            let name = r.trim_start_matches("#/components/schemas/");
            assert!(
                spec["components"]["schemas"].get(name).is_some(),
                "dangling $ref {r}"
            );
        }
    }

    #[test]
    fn distinct_enums_keep_distinct_schemas() {
        // utoipa keys schemas by type name; two types with one name overwrite each other.
        let spec = spec();
        let schemas = &spec["components"]["schemas"];
        assert_eq!(schemas["VerificationStatus"]["enum"][0], "unverified");
        assert_eq!(schemas["ReviewStatus"]["enum"][0], "not_started");
    }

    #[test]
    fn enum_schemas_match_wire_values() {
        let spec = spec();
        let schema = &spec["components"]["schemas"]["OrganizationKind"]["enum"];
        let wire: Vec<serde_json::Value> = kivanta_organizations::OrganizationKind::ALL
            .iter()
            .map(|k| serde_json::to_value(k).expect("serialize"))
            .collect();
        assert_eq!(schema.as_array().expect("enum"), &wire);
    }
}
