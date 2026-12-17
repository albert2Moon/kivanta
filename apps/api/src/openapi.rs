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
        routes::auth::logout,
        routes::auth::request_email_verification,
        routes::auth::confirm_email,
        routes::auth::request_password_reset,
        routes::auth::confirm_password_reset,
        routes::me::me,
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
        routes::invitations::preview,
        routes::invitations::accept,
        routes::projects::list,
        routes::projects::create,
        routes::projects::get,
        routes::projects::list_api_keys,
        routes::projects::create_api_key,
        routes::projects::revoke_api_key,
        routes::credentials::introspect,
        routes::admin::organizations,
        routes::admin::users,
        routes::admin::outbox,
    ),
    modifiers(&SecuritySchemes),
    tags(
        (name = "system", description = "Health and readiness"),
        (name = "auth", description = "Sessions for dashboard users"),
        (name = "identity", description = "The signed-in user"),
        (name = "onboarding", description = "Developer and business onboarding"),
        (name = "organizations", description = "Organizations (tenants) and members"),
        (name = "projects", description = "Projects owned by organizations"),
        (name = "api-keys", description = "Project secret keys"),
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

pub fn spec_json() -> String {
    ApiDoc::openapi()
        .to_pretty_json()
        .unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn spec() -> serde_json::Value {
        serde_json::from_str(&spec_json()).expect("valid JSON")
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
