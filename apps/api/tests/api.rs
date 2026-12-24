//! API integration tests against a real PostgreSQL database.
//!
//! `#[sqlx::test]` creates an isolated database per test and applies all
//! migrations, so these tests also validate the migration files. Requires
//! `DATABASE_URL` pointing at a server where the user may create databases
//! (e.g. the docker compose Postgres).

use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use kivanta_api::{AppState, build_router};
use kivanta_config::{ApiConfig, AppEnv, DatabaseConfig, LogConfig, LogFormat};
use kivanta_core::secret::Secret;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

fn app(pool: PgPool) -> Router {
    app_with(pool, kivanta_payments::engine::Providers::default())
}

const TEST_WEBHOOK_KEY: [u8; 32] = [42; 32];

fn app_with(pool: PgPool, providers: kivanta_payments::engine::Providers) -> Router {
    let config = ApiConfig {
        env: AppEnv::Test,
        bind_addr: "127.0.0.1:0".parse().expect("addr"),
        database: DatabaseConfig {
            url: Secret::new(String::new()),
            max_connections: 1,
            min_connections: 0,
            acquire_timeout: Duration::from_secs(5),
        },
        log: LogConfig {
            format: LogFormat::Pretty,
            filter: "warn".into(),
        },
        cors_allowed_origins: vec!["http://localhost:3000".into()],
        session_ttl: Duration::from_secs(3600),
        request_timeout: Duration::from_secs(30),
        trust_proxy_headers: false,
        auth_rate_limit_per_minute: 1000,
        run_migrations: false,
        storage_dir: std::env::temp_dir()
            .join(format!("kivanta-test-storage-{}", std::process::id())),
        secrets_key: Secret::new(TEST_WEBHOOK_KEY),
        app_base_url: "http://localhost:3000".into(),
    };
    build_router(AppState::new(pool, config).with_providers(providers))
}

async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    let req = match body {
        Some(b) => req
            .header("content-type", "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    let status = res.status();
    assert!(
        res.headers().contains_key("x-request-id"),
        "every response carries x-request-id"
    );
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, json)
}

async fn register(app: &Router, email: &str) -> String {
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/auth/register",
        None,
        Some(json!({ "email": email, "full_name": "Test User", "password": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["token"].as_str().expect("token").to_owned()
}

/// Registers a user and completes developer onboarding. Returns (token, org_id, project_id).
async fn developer(app: &Router, email: &str, org_name: &str) -> (String, String, String) {
    let token = register(app, email).await;
    let (status, body) = call(
        app,
        Method::PUT,
        "/v1/onboarding",
        Some(&token),
        Some(json!({
            "account_type": "developer",
            "current_step": "review",
            "data": {
                "phone": "+256772000000",
                "country_code": "UG",
                "use_case": "School fees collection",
                "organization_name": org_name,
                "project_name": "Mezora"
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/onboarding/complete",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let org = body["data"]["organization"]["id"]
        .as_str()
        .expect("org")
        .to_owned();
    let project = body["data"]["project"]["id"]
        .as_str()
        .expect("project")
        .to_owned();
    (token, org, project)
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn health_and_readiness(pool: PgPool) {
    let app = app(pool);
    let (status, body) = call(&app, Method::GET, "/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    let (status, body) = call(&app, Method::GET, "/ready", None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["checks"]["migrations"], "ok");
    let (status, body) = call(&app, Method::GET, "/v1/openapi.json", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["paths"]["/v1/payments"].is_object());
    assert!(
        body["paths"]["/v1/me"].is_null(),
        "dashboard routes stay private"
    );
    assert!(
        !body["paths"].to_string().contains("/v1/admin"),
        "staff routes stay private"
    );
    let (status, body) = call(&app, Method::GET, "/v1/does-not-exist", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn session_lifecycle(pool: PgPool) {
    let app = app(pool);
    let token = register(&app, "Dev@Example.com").await;
    assert!(token.starts_with("kvs_"));

    let (status, body) = call(&app, Method::GET, "/v1/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["data"]["user"]["email"], "dev@example.com",
        "email is normalised"
    );
    assert!(body["data"]["user"].get("password_hash").is_none());
    assert_eq!(body["data"]["memberships"], json!([]));

    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": "dev@example.com", "password": "wrong password!!" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "unauthenticated");
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": "nobody@example.com", "password": "whatever whatever" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": "DEV@example.com", "password": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let second = body["data"]["token"].as_str().expect("token").to_owned();

    let (status, _) = call(&app, Method::POST, "/v1/auth/logout", Some(&second), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&second), None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "revoked session is rejected"
    );
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK, "other sessions are unaffected");
    let (status, _) = call(&app, Method::GET, "/v1/me", Some("kvs_forged"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&app, Method::GET, "/v1/me", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn registration_validation(pool: PgPool) {
    let app = app(pool);
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/auth/register",
        None,
        Some(json!({ "email": "bad", "full_name": "", "password": "short" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "validation_failed");
    let fields: Vec<&str> = body["error"]["details"]
        .as_array()
        .expect("details")
        .iter()
        .filter_map(|d| d["field"].as_str())
        .collect();
    assert_eq!(fields, ["email", "full_name", "password"]);

    register(&app, "taken@example.com").await;
    let (status, body) = call(&app, Method::POST, "/v1/auth/register", None, Some(json!({ "email": "TAKEN@example.com", "full_name": "X", "password": "another long passphrase" }))).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/auth/register",
        None,
        Some(json!({ "nope": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["details"][0]["field"], "body");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn developer_onboarding_creates_owned_org_and_project(pool: PgPool) {
    let app = app(pool.clone());
    let (token, org, project) = developer(&app, "owner@example.com", "Akili Labs").await;

    let (_, me) = call(&app, Method::GET, "/v1/me", Some(&token), None).await;
    let membership = &me["data"]["memberships"][0];
    assert_eq!(membership["organization"]["id"], org.as_str());
    assert_eq!(membership["organization"]["kind"], "developer");
    assert_eq!(
        membership["organization"]["verification_status"], "unverified",
        "never auto-verified"
    );
    assert_eq!(membership["role"], "org_owner");
    assert!(
        membership["permissions"]
            .as_array()
            .expect("perms")
            .iter()
            .any(|p| p == "projects.manage")
    );
    assert_eq!(me["data"]["onboarding"]["status"], "completed");
    assert_eq!(me["data"]["user"]["phone"], "+256772000000");

    let (status, body) = call(
        &app,
        Method::GET,
        &format!("/v1/projects?organization_id={org}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"][0]["id"], project.as_str());
    assert_eq!(body["data"][0]["slug"], "mezora");

    // Completing twice is rejected: there is no onboarding in progress.
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/onboarding/complete",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "precondition_failed");

    let audited: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_logs WHERE organization_id = $1::uuid")
            .bind(&org)
            .fetch_one(&pool)
            .await
            .expect("count");
    assert!(
        audited >= 3,
        "org, project and onboarding completion are audited"
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn business_onboarding_validates_and_never_verifies(pool: PgPool) {
    let app = app(pool.clone());
    let token = register(&app, "shop@example.com").await;
    let (status, _) = call(&app, Method::PUT, "/v1/onboarding", Some(&token), Some(json!({ "account_type": "business", "current_step": "profile", "data": { "business_name": "Mama's Shop" } }))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/onboarding/complete",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["error"]["details"]
            .as_array()
            .expect("details")
            .iter()
            .any(|d| d["field"] == "data.business_email")
    );

    // Secrets are refused in drafts.
    let (status, _) = call(&app, Method::PUT, "/v1/onboarding", Some(&token), Some(json!({ "account_type": "business", "current_step": "profile", "data": { "password": "x" } }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let data = json!({
        "business_name": "Mama's Shop", "registration_type": "sole_proprietorship", "category": "Retail",
        "country_code": "UG", "business_email": "Shop@Example.com", "business_phone": "+256700000000",
        "address": "Plot 1, Kampala Road", "representative_name": "Mama Shop"
    });
    call(
        &app,
        Method::PUT,
        "/v1/onboarding",
        Some(&token),
        Some(json!({ "account_type": "business", "current_step": "review", "data": data })),
    )
    .await;
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/onboarding/complete",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["organization"]["kind"], "business");
    assert_eq!(
        body["data"]["organization"]["verification_status"],
        "unverified"
    );
    assert!(body["data"]["project"].is_null());
    let verification: String = sqlx::query_scalar(
        "SELECT status FROM verification_records WHERE organization_id = $1::uuid",
    )
    .bind(body["data"]["organization"]["id"].as_str().expect("id"))
    .fetch_one(&pool)
    .await
    .expect("verification record");
    assert_eq!(verification, "not_started");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn organizations_are_isolated(pool: PgPool) {
    let app = app(pool);
    let (a_token, a_org, a_project) = developer(&app, "a@example.com", "Tenant A").await;
    let (b_token, b_org, _) = developer(&app, "b@example.com", "Tenant B").await;
    assert_ne!(a_org, b_org);

    // B cannot see or touch anything of A's — and gets 404, not 403.
    for uri in [
        format!("/v1/organizations/{a_org}"),
        format!("/v1/organizations/{a_org}/members"),
        format!("/v1/organizations/{a_org}/audit-logs"),
        format!("/v1/projects?organization_id={a_org}"),
        format!("/v1/projects/{a_project}"),
        format!("/v1/projects/{a_project}/api-keys"),
    ] {
        let (status, body) = call(&app, Method::GET, &uri, Some(&b_token), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {body}");
    }
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/projects",
        Some(&b_token),
        Some(json!({ "organization_id": a_org, "name": "Intrusion" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/projects/{a_project}/api-keys"),
        Some(&b_token),
        Some(json!({ "name": "x", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, list) = call(&app, Method::GET, "/v1/organizations", Some(&b_token), None).await;
    assert_eq!(list["data"].as_array().map(Vec::len), Some(1));
    assert_eq!(list["data"][0]["organization"]["id"], b_org.as_str());
    assert_eq!(list["data"][0]["role"], "org_owner");

    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/projects/{a_project}"),
        Some(&a_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn roles_limit_actions(pool: PgPool) {
    let app = app(pool.clone());
    let (_, org, project) = developer(&app, "owner@example.com", "Roles Org").await;
    let viewer = register(&app, "viewer@example.com").await;
    sqlx::query(
        "INSERT INTO organization_members (organization_id, user_id, role_id)
         SELECT $1::uuid, u.id, r.id FROM users u, roles r WHERE u.email = 'viewer@example.com' AND r.key = 'org_viewer'",
    )
    .bind(&org)
    .execute(&pool)
    .await
    .expect("add viewer");

    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/projects?organization_id={org}"),
        Some(&viewer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/projects",
        Some(&viewer),
        Some(json!({ "organization_id": org, "name": "Nope" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/projects/{project}/api-keys"),
        Some(&viewer),
        Some(json!({ "name": "x", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn api_key_lifecycle(pool: PgPool) {
    let app = app(pool.clone());
    let (token, org, project) = developer(&app, "keys@example.com", "Keys Org").await;
    let uri = format!("/v1/projects/{project}/api-keys");

    let (status, body) = call(
        &app,
        Method::POST,
        &uri,
        Some(&token),
        Some(json!({ "name": "Server", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let secret = body["data"]["secret"].as_str().expect("secret").to_owned();
    let key_id = body["data"]["api_key"]["id"]
        .as_str()
        .expect("id")
        .to_owned();

    // Everyone who can manage keys is emailed, naming the key.
    let email = kivanta_projects::api_keys::created_email(&pool, key_id.parse().expect("id"))
        .await
        .expect("email")
        .expect("key");
    assert_eq!(email.key_name, "Server");
    assert_eq!(email.recipients.len(), 1);
    assert_eq!(email.recipients[0].0, "keys@example.com");
    let by: Option<String> = sqlx::query_scalar(
        "SELECT payload->>'by_user_id' FROM outbox_events WHERE topic = 'projects.api_key.created'",
    )
    .fetch_one(&pool)
    .await
    .expect("event");
    assert!(by.is_some());
    assert!(secret.starts_with("kv_test_"));
    assert_eq!(body["data"]["api_key"]["key_prefix"], &secret[..16]);

    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT secret_hash FROM api_credentials WHERE id = $1::uuid")
            .bind(&key_id)
            .fetch_one(&pool)
            .await
            .expect("row");
    assert_eq!(stored.len(), 32, "only a hash is stored");
    assert_ne!(stored, secret.as_bytes());

    let (_, list) = call(&app, Method::GET, &uri, Some(&token), None).await;
    assert!(
        list["data"][0].get("secret").is_none(),
        "secret is never listed"
    );

    let (status, body) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["project_id"], project.as_str());
    assert_eq!(body["data"]["organization_id"], org.as_str());
    assert_eq!(body["data"]["environment"], "sandbox");

    // Session tokens are not API keys and vice versa.
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&secret), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body) = call(
        &app,
        Method::POST,
        &uri,
        Some(&token),
        Some(json!({ "name": "Prod", "environment": "live" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "live keys need verification: {body}"
    );
    assert_eq!(body["error"]["code"], "precondition_failed");

    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("{uri}/{key_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "revoked keys stop working"
    );
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("{uri}/{key_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "revoking twice is a 404");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn admin_requires_platform_role(pool: PgPool) {
    let app = app(pool.clone());
    let (token, _, _) = developer(&app, "admin@example.com", "Some Org").await;
    for uri in [
        "/v1/admin/users",
        "/v1/admin/organizations",
        "/v1/admin/system/outbox",
    ] {
        let (status, _) = call(&app, Method::GET, uri, Some(&token), None).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "organization owners are not platform staff: {uri}"
        );
    }

    let user_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'admin@example.com'")
            .fetch_one(&pool)
            .await
            .expect("user");
    kivanta_access::grant_platform_role(&pool, user_id, "platform_support", None)
        .await
        .expect("grant");
    mfa_on(&pool, user_id).await;
    let (status, body) = call(
        &app,
        Method::GET,
        "/v1/admin/organizations",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["project_count"], 1);
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/admin/system/outbox",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "support is read-only");

    kivanta_access::grant_platform_role(&pool, user_id, "platform_super_admin", None)
        .await
        .expect("grant");
    mfa_on(&pool, user_id).await;
    let (status, body) = call(
        &app,
        Method::GET,
        "/v1/admin/system/outbox",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["data"]["pending"].as_i64().expect("pending") >= 1);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn seeded_permissions_match_rust_enums(pool: PgPool) {
    let mut db_org: Vec<String> =
        sqlx::query_scalar("SELECT key FROM permissions WHERE scope = 'organization' ORDER BY key")
            .fetch_all(&pool)
            .await
            .expect("permissions");
    let mut rust_org: Vec<String> = kivanta_access::Permission::ALL
        .iter()
        .map(|p| p.as_str().to_owned())
        .collect();
    rust_org.sort();
    db_org.sort();
    assert_eq!(db_org, rust_org);

    let mut db_platform: Vec<String> =
        sqlx::query_scalar("SELECT key FROM permissions WHERE scope = 'platform' ORDER BY key")
            .fetch_all(&pool)
            .await
            .expect("permissions");
    let mut rust_platform: Vec<String> = kivanta_access::PlatformPermission::ALL
        .iter()
        .map(|p| p.as_str().to_owned())
        .collect();
    rust_platform.sort();
    db_platform.sort();
    assert_eq!(db_platform, rust_platform);

    // The owner role holds every organization permission; viewers only read ones.
    let owner: i64 = sqlx::query_scalar("SELECT count(*) FROM role_permissions rp JOIN roles r ON r.id = rp.role_id WHERE r.key = 'org_owner'")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(owner as usize, rust_org.len());
    let viewer_writes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM role_permissions rp JOIN roles r ON r.id = rp.role_id WHERE r.key = 'org_viewer' AND rp.permission_key NOT LIKE '%.read'",
    )
    .fetch_one(&pool)
    .await
    .expect("count");
    assert_eq!(viewer_writes, 0);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn database_enforces_invariants(pool: PgPool) {
    let app = app(pool.clone());
    developer(&app, "audit@example.com", "Audit Org").await;

    let err = sqlx::query("UPDATE audit_logs SET action = 'tampered.action'")
        .execute(&pool)
        .await;
    assert!(err.is_err(), "audit logs are append-only");
    let err = sqlx::query("DELETE FROM audit_logs").execute(&pool).await;
    assert!(err.is_err(), "audit logs cannot be deleted");

    // A credential cannot point at a project of another organization.
    let err = sqlx::query(
        "INSERT INTO api_credentials (project_id, organization_id, environment, name, key_prefix, secret_hash, created_by)
         SELECT p.id, gen_random_uuid(), 'sandbox', 'x', 'kv_test_x', decode(repeat('ab', 32), 'hex'), p.created_by FROM projects p LIMIT 1",
    )
    .execute(&pool)
    .await;
    assert!(
        err.is_err(),
        "composite FK keeps credentials inside their organization"
    );

    // Organization roles cannot be granted platform-wide.
    let err = sqlx::query(
        "INSERT INTO platform_role_assignments (user_id, role_id) SELECT u.id, r.id FROM users u, roles r WHERE r.key = 'org_owner' LIMIT 1",
    )
    .execute(&pool)
    .await;
    assert!(err.is_err(), "role scope is enforced by the database");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn outbox_claims_retries_and_completes(pool: PgPool) {
    let app = app(pool.clone());
    register(&app, "outbox@example.com").await;

    let claimed = kivanta_outbox::claim_batch(&pool, "w1", 10, Duration::from_secs(60))
        .await
        .expect("claim");
    assert_eq!(claimed.len(), 1);
    let event = &claimed[0];
    assert_eq!(event.topic, kivanta_outbox::topics::USER_REGISTERED);
    assert_eq!(event.attempts, 1);

    // A second worker cannot claim a leased event.
    assert!(
        kivanta_outbox::claim_batch(&pool, "w2", 10, Duration::from_secs(60))
            .await
            .expect("claim")
            .is_empty()
    );

    let outcome = kivanta_outbox::mark_failed(&pool, event, "w1", "smtp timeout")
        .await
        .expect("fail");
    assert!(matches!(
        outcome,
        kivanta_outbox::FailureOutcome::RetryScheduled { .. }
    ));
    assert!(
        kivanta_outbox::claim_batch(&pool, "w2", 10, Duration::from_secs(60))
            .await
            .expect("claim")
            .is_empty(),
        "backoff delays the retry"
    );

    sqlx::query("UPDATE outbox_events SET available_at = now()")
        .execute(&pool)
        .await
        .expect("fast-forward");
    let retried = kivanta_outbox::claim_batch(&pool, "w2", 10, Duration::from_secs(60))
        .await
        .expect("claim");
    assert_eq!(retried[0].attempts, 2);
    assert!(
        !kivanta_outbox::mark_completed(&pool, retried[0].id, "w1")
            .await
            .expect("complete"),
        "stale worker cannot complete"
    );
    assert!(
        kivanta_outbox::mark_completed(&pool, retried[0].id, "w2")
            .await
            .expect("complete")
    );
    let stats = kivanta_outbox::stats(&pool).await.expect("stats");
    assert_eq!((stats.pending, stats.completed), (0, 1));
}

async fn issue_token(
    pool: &PgPool,
    email: &str,
    purpose: kivanta_identity::user_tokens::TokenPurpose,
) -> String {
    let user_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .expect("user");
    let mut conn = pool.acquire().await.expect("conn");
    kivanta_identity::user_tokens::issue(&mut conn, user_id, purpose)
        .await
        .expect("issue")
}

async fn outbox_count(pool: &PgPool, topic: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM outbox_events WHERE topic = $1")
        .bind(topic)
        .fetch_one(pool)
        .await
        .expect("count")
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn email_verification_flow(pool: PgPool) {
    use kivanta_identity::user_tokens::TokenPurpose;
    use kivanta_outbox::topics;
    let app = app(pool.clone());
    let token = register(&app, "verify@example.com").await;
    // Registration itself queues the first verification email.
    assert_eq!(outbox_count(&pool, topics::USER_REGISTERED).await, 1);

    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/email-verification/request",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        outbox_count(&pool, topics::EMAIL_VERIFICATION_REQUESTED).await,
        1
    );
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/email-verification/request",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A newer link replaces older ones.
    let old = issue_token(&pool, "verify@example.com", TokenPurpose::EmailVerification).await;
    let link = issue_token(&pool, "verify@example.com", TokenPurpose::EmailVerification).await;
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/auth/email-verification/confirm",
        None,
        Some(json!({ "token": old })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "superseded link: {body}");

    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/auth/email-verification/confirm",
        None,
        Some(json!({ "token": link })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"]["email_verified_at"].is_string());
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/auth/email-verification/confirm",
        None,
        Some(json!({ "token": link })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "single use");
    assert_eq!(body["error"]["code"], "precondition_failed");

    // Already verified: request is accepted but nothing new is queued.
    call(
        &app,
        Method::POST,
        "/v1/auth/email-verification/request",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(
        outbox_count(&pool, topics::EMAIL_VERIFICATION_REQUESTED).await,
        1
    );

    // Tokens are stored only as hashes.
    let plaintext_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_tokens WHERE token_hash = convert_to($1, 'UTF8')",
    )
    .bind(&link)
    .fetch_one(&pool)
    .await
    .expect("count");
    assert_eq!(plaintext_rows, 0);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn password_reset_flow(pool: PgPool) {
    use kivanta_identity::user_tokens::TokenPurpose;
    use kivanta_outbox::topics;
    let app = app(pool.clone());
    let session = register(&app, "reset@example.com").await;

    // Unknown and known emails get the same answer; only the known one queues an email.
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/password-reset/request",
        None,
        Some(json!({ "email": "nobody@example.com" })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        outbox_count(&pool, topics::PASSWORD_RESET_REQUESTED).await,
        0
    );
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/password-reset/request",
        None,
        Some(json!({ "email": "RESET@example.com" })),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        outbox_count(&pool, topics::PASSWORD_RESET_REQUESTED).await,
        1
    );

    let link = issue_token(&pool, "reset@example.com", TokenPurpose::PasswordReset).await;
    // A verification token can't be used to reset a password.
    let wrong_kind = issue_token(&pool, "reset@example.com", TokenPurpose::EmailVerification).await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/password-reset/confirm",
        None,
        Some(json!({ "token": wrong_kind, "password": "a brand new passphrase" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/auth/password-reset/confirm",
        None,
        Some(json!({ "token": link, "password": "short" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/password-reset/confirm",
        None,
        Some(json!({ "token": link, "password": "a brand new passphrase" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "policy failure did not use up the link"
    );

    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&session), None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "existing sessions are signed out"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": "reset@example.com", "password": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "old password no longer works"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": "reset@example.com", "password": "a brand new passphrase" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/password-reset/confirm",
        None,
        Some(json!({ "token": link, "password": "yet another passphrase" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "single use");

    // Expired links are refused.
    let expired = issue_token(&pool, "reset@example.com", TokenPurpose::PasswordReset).await;
    sqlx::query("UPDATE user_tokens SET created_at = now() - interval '3 hours', expires_at = now() - interval '1 hour' WHERE consumed_at IS NULL")
        .execute(&pool)
        .await
        .expect("expire");
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/password-reset/confirm",
        None,
        Some(json!({ "token": expired, "password": "yet another passphrase" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let audited: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_logs WHERE action IN ('user.password_reset_requested', 'user.password_reset')")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(audited, 2);
}

/// Creates an invitation through the API and "sends" it the way the worker does,
/// returning (invitation_id, link token).
async fn invite(
    app: &Router,
    pool: &PgPool,
    token: &str,
    org: &str,
    email: &str,
    role: &str,
) -> (String, String) {
    let (status, body) = call(
        app,
        Method::POST,
        &format!("/v1/organizations/{org}/invitations"),
        Some(token),
        Some(json!({ "email": email, "role": role })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["data"]["id"].as_str().expect("id").to_owned();
    (id.clone(), send_invitation(pool, &id).await)
}

async fn send_invitation(pool: &PgPool, id: &str) -> String {
    let mut conn = pool.acquire().await.expect("conn");
    kivanta_organizations::invitations::prepare_email(&mut conn, id.parse().expect("uuid"))
        .await
        .expect("prepare")
        .expect("pending invitation")
        .token
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn invitation_lifecycle(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org, _) = developer(&app, "owner@example.com", "Invite Org").await;
    // More branches or members than the free plan allows.
    subscribe(&pool, &org, "scale").await;
    let uri = format!("/v1/organizations/{org}/invitations");

    let (link_id, link) = invite(
        &app,
        &pool,
        &owner,
        &org,
        "New@Example.com",
        "org_developer",
    )
    .await;
    assert_eq!(
        outbox_count(&pool, kivanta_outbox::topics::INVITATION_SEND_REQUESTED).await,
        1
    );
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&owner),
        Some(json!({ "email": "new@example.com", "role": "org_viewer" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "one pending invitation per address"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&owner),
        Some(json!({ "email": "owner@example.com", "role": "org_viewer" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "already a member");
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&owner),
        Some(json!({ "email": "bad", "role": "org_viewer" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&owner),
        Some(json!({ "email": "x@example.com", "role": "org_owner" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "owner role can't be invited"
    );

    let (_, list) = call(&app, Method::GET, &uri, Some(&owner), None).await;
    assert_eq!(list["data"][0]["id"], link_id.as_str());
    assert_eq!(list["data"][0]["email"], "new@example.com");
    assert!(list["data"][0]["sent_at"].is_string());
    assert!(list["data"][0].get("token_hash").is_none());

    let (status, preview) = call(
        &app,
        Method::POST,
        "/v1/invitations/preview",
        None,
        Some(json!({ "token": link })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preview["data"]["organization_name"], "Invite Org");
    assert_eq!(preview["data"]["role"], "org_developer");
    assert_eq!(preview["data"]["state"], "pending");
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/invitations/preview",
        None,
        Some(json!({ "token": "made-up" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Only the invited address can accept.
    let stranger = register(&app, "other@example.com").await;
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&stranger),
        Some(json!({ "token": link })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        None,
        Some(json!({ "token": link })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let invitee = register(&app, "new@example.com").await;
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&invitee),
        Some(json!({ "token": link })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["organization_id"], org.as_str());
    let (_, me) = call(&app, Method::GET, "/v1/me", Some(&invitee), None).await;
    assert_eq!(me["data"]["memberships"][0]["role"], "org_developer");
    assert!(
        me["data"]["user"]["email_verified_at"].is_string(),
        "accepting proves the inbox"
    );
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/projects?organization_id={org}"),
        Some(&invitee),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "new member has access");

    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&invitee),
        Some(json!({ "token": link })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "single use");
    let (_, preview) = call(
        &app,
        Method::POST,
        "/v1/invitations/preview",
        None,
        Some(json!({ "token": link })),
    )
    .await;
    assert_eq!(preview["data"]["state"], "accepted");
    let (_, list) = call(&app, Method::GET, &uri, Some(&owner), None).await;
    assert_eq!(list["data"].as_array().map(Vec::len), Some(0));
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn invitation_resend_revoke_and_expiry(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org, _) = developer(&app, "owner@example.com", "Resend Org").await;
    let (id, first) = invite(&app, &pool, &owner, &org, "guest@example.com", "org_viewer").await;

    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{org}/invitations/{id}/resend"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let second = send_invitation(&pool, &id).await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/invitations/preview",
        None,
        Some(json!({ "token": first })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "resending replaces the old link"
    );

    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("/v1/organizations/{org}/invitations/{id}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, preview) = call(
        &app,
        Method::POST,
        "/v1/invitations/preview",
        None,
        Some(json!({ "token": second })),
    )
    .await;
    assert_eq!(preview["data"]["state"], "revoked");
    let guest = register(&app, "guest@example.com").await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&guest),
        Some(json!({ "token": second })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Expired invitations can't be accepted, and the address can be invited again.
    let (_, third) = invite(&app, &pool, &owner, &org, "guest@example.com", "org_viewer").await;
    sqlx::query("UPDATE organization_invitations SET created_at = now() - interval '9 days', expires_at = now() - interval '1 day' WHERE status = 'pending'")
        .execute(&pool)
        .await
        .expect("expire");
    let (_, preview) = call(
        &app,
        Method::POST,
        "/v1/invitations/preview",
        None,
        Some(json!({ "token": third })),
    )
    .await;
    assert_eq!(preview["data"]["state"], "expired");
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&guest),
        Some(json!({ "token": third })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{org}/invitations"),
        Some(&owner),
        Some(json!({ "email": "guest@example.com", "role": "org_viewer" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "re-invite after expiry: {body}"
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn invitations_respect_roles_and_tenants(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org, _) = developer(&app, "owner@example.com", "Org A").await;
    // More branches or members than the free plan allows.
    subscribe(&pool, &org, "scale").await;
    let (other_owner, other_org, _) = developer(&app, "b@example.com", "Org B").await;
    let (id, link) = invite(
        &app,
        &pool,
        &owner,
        &org,
        "viewer@example.com",
        "org_viewer",
    )
    .await;
    let _ = id;
    let viewer = register(&app, "viewer@example.com").await;
    call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&viewer),
        Some(json!({ "token": link })),
    )
    .await;

    let uri = format!("/v1/organizations/{org}/invitations");
    let (status, _) = call(&app, Method::GET, &uri, Some(&viewer), None).await;
    assert_eq!(status, StatusCode::OK, "viewers can see invitations");
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&viewer),
        Some(json!({ "email": "x@example.com", "role": "org_viewer" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "viewers can't invite");
    let (status, _) = call(&app, Method::GET, &uri, Some(&other_owner), None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "other tenants can't see invitations"
    );

    // Another organization's owner can't revoke this organization's invitations.
    let (pending, _) = invite(&app, &pool, &owner, &org, "later@example.com", "org_viewer").await;
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("/v1/organizations/{other_org}/invitations/{pending}"),
        Some(&other_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn member_role_changes_and_removal(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org, _) = developer(&app, "owner@example.com", "Team Org").await;
    // More branches or members than the free plan allows.
    subscribe(&pool, &org, "scale").await;
    let (_, admin_link) = invite(&app, &pool, &owner, &org, "admin@example.com", "org_admin").await;
    let admin = register(&app, "admin@example.com").await;
    call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&admin),
        Some(json!({ "token": admin_link })),
    )
    .await;
    let (_, dev_link) = invite(
        &app,
        &pool,
        &owner,
        &org,
        "dev@example.com",
        "org_developer",
    )
    .await;
    let dev = register(&app, "dev@example.com").await;
    call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&dev),
        Some(json!({ "token": dev_link })),
    )
    .await;

    let id_of = |email: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, uuid::Uuid>("SELECT id FROM users WHERE email = $1")
                .bind(email)
                .fetch_one(&pool)
                .await
                .expect("user")
        }
    };
    let (owner_id, admin_id, dev_id) = (
        id_of("owner@example.com").await,
        id_of("admin@example.com").await,
        id_of("dev@example.com").await,
    );
    let member = |id: uuid::Uuid| format!("/v1/organizations/{org}/members/{id}");

    let (status, _) = call(
        &app,
        Method::PATCH,
        &member(dev_id),
        Some(&admin),
        Some(json!({ "role": "org_finance" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, members) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/members"),
        Some(&owner),
        None,
    )
    .await;
    assert!(
        members["data"]
            .as_array()
            .expect("members")
            .iter()
            .any(|m| m["email"] == "dev@example.com" && m["role"] == "org_finance")
    );

    let (status, _) = call(
        &app,
        Method::PATCH,
        &member(owner_id),
        Some(&admin),
        Some(json!({ "role": "org_viewer" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "the owner's role can't be changed"
    );
    let (status, _) = call(&app, Method::DELETE, &member(owner_id), Some(&admin), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "the owner can't be removed");
    let (status, _) = call(
        &app,
        Method::PATCH,
        &member(admin_id),
        Some(&admin),
        Some(json!({ "role": "org_viewer" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "no changes to your own membership"
    );
    let (status, _) = call(
        &app,
        Method::PATCH,
        &member(admin_id),
        Some(&dev),
        Some(json!({ "role": "org_viewer" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "finance can't manage members"
    );

    let (status, _) = call(&app, Method::DELETE, &member(dev_id), Some(&admin), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/projects?organization_id={org}"),
        Some(&dev),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "removed members lose access immediately"
    );

    // A removed member can be invited back.
    let (_, back) = invite(&app, &pool, &owner, &org, "dev@example.com", "org_viewer").await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&dev),
        Some(json!({ "token": back })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/projects?organization_id={org}"),
        Some(&dev),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

const PDF: &[u8] = b"%PDF-1.7\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";

async fn upload_document(
    app: &Router,
    token: &str,
    org: &str,
    kind: &str,
    file_name: &str,
    bytes: &[u8],
) -> (StatusCode, Value) {
    let boundary = "kivanta-test-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\n{kind}\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/v1/organizations/{org}/verification/documents"))
        .header("authorization", format!("Bearer {token}"))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    let status = res.status();
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn business(app: &Router, email: &str, name: &str) -> (String, String) {
    let token = register(app, email).await;
    let data = json!({
        "business_name": name, "registration_type": "limited_company", "category": "Retail",
        "country_code": "UG", "business_email": email, "business_phone": "+256700000000",
        "address": "Plot 1, Kampala Road", "representative_name": "Grace Nalongo"
    });
    call(
        app,
        Method::PUT,
        "/v1/onboarding",
        Some(&token),
        Some(json!({ "account_type": "business", "current_step": "review", "data": data })),
    )
    .await;
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/onboarding/complete",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (
        token,
        body["data"]["organization"]["id"]
            .as_str()
            .expect("org")
            .to_owned(),
    )
}

async fn staff(app: &Router, pool: &PgPool, email: &str, role: &str) -> String {
    let token = register(app, email).await;
    let id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .expect("user");
    kivanta_access::grant_platform_role(pool, id, role, None)
        .await
        .expect("grant");
    // Control needs two-factor sign-in; tests mark it on directly.
    sqlx::query("UPDATE users SET totp_secret = '\\x00', totp_enabled_at = now() WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .expect("mfa");
    token
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn staff_need_two_factor_for_control(pool: PgPool) {
    use kivanta_identity::mfa::{code_at, unbase32};
    let app = app(pool.clone());
    let email = "ops@kivanta.test";
    let token = register(&app, email).await;
    let id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(&pool)
        .await
        .expect("user");
    kivanta_access::grant_platform_role(&pool, id, "platform_super_admin", None)
        .await
        .expect("grant");
    let other = register_login(&app, email).await;

    // Staff without two-factor can't use Control.
    let (status, body) = call(&app, Method::GET, "/v1/admin/billing", Some(&token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "mfa_required");

    // Set up: a wrong code is refused, the right one turns it on.
    let (status, body) = call(&app, Method::POST, "/v1/me/mfa/setup", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let secret = unbase32(body["data"]["secret"].as_str().expect("secret")).expect("base32");
    assert!(
        body["data"]["otpauth_uri"]
            .as_str()
            .expect("uri")
            .starts_with("otpauth://totp/Kivanta%3A")
    );
    let step = chrono::Utc::now().timestamp() / 30;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/me/mfa/enable",
        Some(&token),
        Some(json!({ "code": "000000" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/me/mfa/enable",
        Some(&token),
        Some(json!({ "code": code_at(&secret, step) })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let codes: Vec<String> = body["data"]["recovery_codes"]
        .as_array()
        .expect("codes")
        .iter()
        .map(|c| c.as_str().expect("code").to_owned())
        .collect();
    assert_eq!(codes.len(), 10);
    let (status, _) = call(&app, Method::GET, "/v1/admin/billing", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK, "this session stays");
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&other), None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "other sessions are signed out"
    );

    // Signing in now needs a code; a used code can't be replayed.
    let login = || async {
        let (status, body) = call(
            &app,
            Method::POST,
            "/v1/auth/login",
            None,
            Some(json!({ "email": email, "password": "correct horse battery staple" })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(
            body["data"]["token"].is_null(),
            "no session before the code"
        );
        body["data"]["mfa_challenge"]
            .as_str()
            .expect("challenge")
            .to_owned()
    };
    let challenge = login().await;
    let finish = |challenge: String, code: String| {
        let app = app.clone();
        async move {
            call(
                &app,
                Method::POST,
                "/v1/auth/login/mfa",
                None,
                Some(json!({ "challenge": challenge, "code": code })),
            )
            .await
        }
    };
    let (status, _) = finish(challenge.clone(), code_at(&secret, step)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "replayed code");
    let (status, body) = finish(challenge.clone(), code_at(&secret, step + 1)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["data"]["token"]
            .as_str()
            .expect("token")
            .starts_with("kvs_")
    );
    let (status, _) = finish(challenge, code_at(&secret, step + 1)).await;
    assert_ne!(status, StatusCode::OK, "a challenge works once");

    // A recovery code works once.
    let challenge = login().await;
    let (status, _) = finish(challenge.clone(), codes[0].to_uppercase()).await;
    assert_eq!(status, StatusCode::OK);
    let challenge = login().await;
    let (status, _) = finish(challenge, codes[0].clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, body) = call(&app, Method::GET, "/v1/me/mfa", Some(&token), None).await;
    assert_eq!(body["data"]["recovery_codes_left"], 9);
    let (_, body) = call(&app, Method::GET, "/v1/me", Some(&token), None).await;
    assert_eq!(body["data"]["user"]["mfa_enabled"], true);

    // Turning it off emails a security alert.
    let alerts = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT payload->>'kind' FROM outbox_events WHERE topic = 'identity.security_alert'",
        )
        .fetch_all(&pool)
        .await
        .expect("alerts")
    };
    assert!(!alerts().await.contains(&"mfa_disabled".to_owned()));
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/me/mfa/disable",
        Some(&token),
        Some(json!({ "password": "correct horse battery staple", "code": codes[1] })),
    )
    .await;
    assert!(status.is_success(), "{status} {body}");
    assert!(alerts().await.contains(&"mfa_disabled".to_owned()));
    let (_, body) = call(&app, Method::GET, "/v1/me", Some(&token), None).await;
    assert_eq!(body["data"]["user"]["mfa_enabled"], false);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn staff_join_by_invitation(pool: PgPool) {
    let app = app(pool.clone());
    let admin = staff(&app, &pool, "admin@kivanta.test", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@kivanta.test", "platform_support").await;
    let base = "/v1/admin/staff/invitations";
    let invite = |email: &'static str, role: &'static str| {
        let app = app.clone();
        let admin = admin.clone();
        async move {
            call(
                &app,
                Method::POST,
                base,
                Some(&admin),
                Some(json!({ "email": email, "role": role })),
            )
            .await
        }
    };
    let link = |id: String| {
        let pool = pool.clone();
        async move {
            let mut conn = pool.acquire().await.expect("conn");
            kivanta_organizations::staff_invitations::prepare_email(
                &mut conn,
                id.parse().expect("uuid"),
            )
            .await
            .expect("prepare")
            .expect("pending")
            .token
        }
    };

    // Only staff who manage the system can invite.
    let (status, _) = call(
        &app,
        Method::POST,
        base,
        Some(&support),
        Some(json!({ "email": "new@kivanta.test", "role": "platform_support" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = invite("New.Person@Kivanta.test", "platform_support").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["email"], "new.person@kivanta.test");
    let id = body["data"]["id"].as_str().expect("id").to_owned();
    let (status, _) = invite("new.person@kivanta.test", "platform_support").await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "one pending invitation per address"
    );
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox_events WHERE topic = 'control.staff_invitation.send_requested'",
    )
    .fetch_one(&pool)
    .await
    .expect("queued");
    assert_eq!(queued, 1);

    // Resending replaces the link.
    let old = link(id.clone()).await;
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{base}/{id}/resend"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let token = link(id.clone()).await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/staff-invitations/preview",
        None,
        Some(json!({ "token": old })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "the old link stops working");
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/staff-invitations/preview",
        None,
        Some(json!({ "token": token })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["state"], "pending");
    assert_eq!(body["data"]["account_exists"], false);
    assert_eq!(body["data"]["role"], "platform_support");

    // The invitee sets their own name and password, and is signed in.
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/staff-invitations/join",
        None,
        Some(json!({ "token": token, "full_name": "New Person", "password": "short" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(&app, Method::POST, "/v1/staff-invitations/join", None,
        Some(json!({ "token": token, "full_name": "New Person", "password": "correct horse battery staple" }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let session = body["data"]["token"].as_str().expect("token").to_owned();
    assert!(
        !body["data"]["user"]["email_verified_at"].is_null(),
        "the link proves the inbox"
    );
    let (_, me) = call(&app, Method::GET, "/v1/me", Some(&session), None).await;
    assert!(
        me["data"]["platform"]["roles"]
            .as_array()
            .expect("roles")
            .iter()
            .any(|r| r == "platform_support")
    );
    // Control still waits for two-factor.
    let (status, body) = call(&app, Method::GET, "/v1/admin/staff", Some(&session), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "mfa_required");
    // The link works once.
    let (status, _) = call(&app, Method::POST, "/v1/staff-invitations/join", None,
        Some(json!({ "token": token, "full_name": "Someone", "password": "correct horse battery staple" }))).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Someone with an account already signs in and accepts; the email must match.
    let existing = register(&app, "shopkeeper@example.com").await;
    let (_, body) = invite("shopkeeper@example.com", "platform_super_admin").await;
    let token = link(body["data"]["id"].as_str().expect("id").to_owned()).await;
    let (_, body) = call(
        &app,
        Method::POST,
        "/v1/staff-invitations/preview",
        None,
        Some(json!({ "token": token })),
    )
    .await;
    assert_eq!(body["data"]["account_exists"], true);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/staff-invitations/join",
        None,
        Some(
            json!({ "token": token, "full_name": "X", "password": "correct horse battery staple" }),
        ),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "has an account: sign in instead"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/staff-invitations/accept",
        Some(&session),
        Some(json!({ "token": token })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "another address");
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/staff-invitations/accept",
        Some(&existing),
        Some(json!({ "token": token })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Cancelled invitations stop working and leave the list.
    let (_, body) = invite("gone@kivanta.test", "platform_support").await;
    let gone = body["data"]["id"].as_str().expect("id").to_owned();
    let token = link(gone.clone()).await;
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("{base}/{gone}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = call(
        &app,
        Method::POST,
        "/v1/staff-invitations/preview",
        None,
        Some(json!({ "token": token })),
    )
    .await;
    assert_eq!(body["data"]["state"], "revoked");
    let (_, body) = call(&app, Method::GET, base, Some(&admin), None).await;
    assert_eq!(body["data"].as_array().expect("list").len(), 0);
}

/// Marks two-factor sign-in on, which Control requires.
async fn mfa_on(pool: &PgPool, user_id: uuid::Uuid) {
    sqlx::query("UPDATE users SET totp_secret = '\\x00', totp_enabled_at = now() WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await
        .expect("mfa");
}

/// Signs in again (a second session) and returns its token.
async fn register_login(app: &Router, email: &str) -> String {
    let (status, body) = call(
        app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": email, "password": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["data"]["token"].as_str().expect("token").to_owned()
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn verification_review_flow(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Mama Nalongo Shop").await;
    let reviewer = staff(&app, &pool, "reviewer@example.com", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@example.com", "platform_support").await;
    let uri = format!("/v1/organizations/{org}/verification");

    let (status, v) = call(&app, Method::GET, &uri, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["status"], "not_started");
    assert_eq!(v["data"]["requirements"].as_array().map(Vec::len), Some(4));
    assert_eq!(v["data"]["can_submit"], false);

    // Content is checked, not the file name.
    let (status, _) = upload_document(
        &app,
        &owner,
        &org,
        "certificate_of_registration",
        "cert.pdf",
        b"<html>not a pdf</html>",
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = upload_document(&app, &owner, &org, "owner_id", "id.pdf", PDF).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "not a business document"
    );
    let (status, first) = upload_document(
        &app,
        &owner,
        &org,
        "certificate_of_registration",
        "cert-old.pdf",
        PDF,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, doc) = upload_document(
        &app,
        &owner,
        &org,
        "certificate_of_registration",
        "cert.pdf",
        PDF,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(doc["data"]["content_type"], "application/pdf");

    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{uri}/submit"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "required documents missing");
    upload_document(&app, &owner, &org, "tin_certificate", "tin.png", PNG).await;
    upload_document(&app, &owner, &org, "representative_id", "id.pdf", PDF).await;
    let (_, v) = call(&app, Method::GET, &uri, Some(&owner), None).await;
    assert_eq!(v["data"]["can_submit"], true);
    let cert = v["data"]["requirements"]
        .as_array()
        .expect("reqs")
        .iter()
        .find(|r| r["kind"] == "certificate_of_registration")
        .expect("cert")
        .clone();
    assert_eq!(
        cert["document"]["file_name"], "cert.pdf",
        "replacement is current"
    );

    let (status, v) = call(
        &app,
        Method::POST,
        &format!("{uri}/submit"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(v["data"]["status"], "submitted");
    let (_, me) = call(&app, Method::GET, "/v1/me", Some(&owner), None).await;
    assert_eq!(
        me["data"]["memberships"][0]["organization"]["verification_status"],
        "pending"
    );
    let (status, _) =
        upload_document(&app, &owner, &org, "proof_of_address", "bill.pdf", PDF).await;
    assert_eq!(status, StatusCode::CONFLICT, "locked while under review");

    // Reviewers.
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/admin/verifications",
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "not staff");
    let (status, queue) = call(
        &app,
        Method::GET,
        "/v1/admin/verifications",
        Some(&reviewer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = queue["data"][0]["id"].as_str().expect("id").to_owned();
    assert_eq!(queue["data"][0]["documents_uploaded"], 3);
    assert_eq!(queue["data"][0]["documents_required"], 3);
    let (_, detail) = call(
        &app,
        Method::GET,
        &format!("/v1/admin/verifications/{id}"),
        Some(&support),
        None,
    )
    .await;
    assert_eq!(detail["data"]["organization_name"], "Mama Nalongo Shop");
    let doc_id = doc["data"]["id"].as_str().expect("doc");

    let file_uri = format!("/v1/admin/verifications/{id}/documents/{doc_id}");
    let (status, _) = call(&app, Method::GET, &file_uri, Some(&support), None).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "support can't open documents"
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&file_uri)
                .header("authorization", format!("Bearer {reviewer}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("res");
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "application/pdf");
    assert_eq!(
        res.into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes()
            .as_ref(),
        PDF
    );
    let viewed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'verification.document_viewed'",
    )
    .fetch_one(&pool)
    .await
    .expect("count");
    assert_eq!(viewed, 1, "document views are audited");

    // Reject (reason required), resubmit, approve.
    let decide = format!("/v1/admin/verifications/{id}/decision");
    let (status, _) = call(
        &app,
        Method::POST,
        &decide,
        Some(&reviewer),
        Some(json!({ "decision": "reject" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(
        &app,
        Method::POST,
        &decide,
        Some(&support),
        Some(json!({ "decision": "approve" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "support can't decide");
    let (status, _) = call(
        &app,
        Method::POST,
        &decide,
        Some(&reviewer),
        Some(json!({ "decision": "reject", "reason": "The TIN certificate has expired." })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, v) = call(&app, Method::GET, &uri, Some(&owner), None).await;
    assert_eq!(v["data"]["status"], "rejected");
    assert_eq!(
        v["data"]["rejection_reason"],
        "The TIN certificate has expired."
    );
    assert_eq!(v["data"]["editable"], true);
    assert_eq!(
        outbox_count(&pool, kivanta_outbox::topics::VERIFICATION_DECIDED).await,
        1
    );

    upload_document(&app, &owner, &org, "tin_certificate", "tin-2026.pdf", PDF).await;
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{uri}/submit"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::POST,
        &decide,
        Some(&reviewer),
        Some(json!({ "decision": "approve" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, me) = call(&app, Method::GET, "/v1/me", Some(&owner), None).await;
    assert_eq!(
        me["data"]["memberships"][0]["organization"]["verification_status"],
        "verified"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        &decide,
        Some(&reviewer),
        Some(json!({ "decision": "approve" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "already decided");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn verification_is_tenant_scoped_and_conflict_free(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Shop A").await;
    let (other, _) = business(&app, "other@example.com", "Shop B").await;
    let uri = format!("/v1/organizations/{org}/verification");
    let (status, _) = call(&app, Method::GET, &uri, Some(&other), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = upload_document(&app, &other, &org, "tin_certificate", "x.pdf", PDF).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    for kind in [
        "certificate_of_registration",
        "tin_certificate",
        "representative_id",
    ] {
        upload_document(&app, &owner, &org, kind, "doc.pdf", PDF).await;
    }
    call(
        &app,
        Method::POST,
        &format!("{uri}/submit"),
        Some(&owner),
        None,
    )
    .await;

    // A reviewer who belongs to the organisation can't decide on it.
    let owner_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'shop@example.com'")
            .fetch_one(&pool)
            .await
            .expect("user");
    kivanta_access::grant_platform_role(&pool, owner_id, "platform_super_admin", None)
        .await
        .expect("grant");
    mfa_on(&pool, owner_id).await;
    let (_, queue) = call(
        &app,
        Method::GET,
        "/v1/admin/verifications",
        Some(&owner),
        None,
    )
    .await;
    let id = queue["data"][0]["id"].as_str().expect("id");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/verifications/{id}/decision"),
        Some(&owner),
        Some(json!({ "decision": "approve" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_suspends_and_reactivates_organizations(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org, project) = developer(&app, "owner@example.com", "Suspend Org").await;
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@example.com", "platform_support").await;
    let (_, key) = call(
        &app,
        Method::POST,
        &format!("/v1/projects/{project}/api-keys"),
        Some(&owner),
        Some(json!({ "name": "k", "environment": "sandbox" })),
    )
    .await;
    let secret = key["data"]["secret"].as_str().expect("secret").to_owned();
    let uri = format!("/v1/admin/organizations/{org}/suspension");

    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&admin),
        Some(json!({ "suspended": true })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "reason required");
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&support),
        Some(json!({ "suspended": true, "reason": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "support can't suspend");
    let (status, body) = call(
        &app,
        Method::POST,
        &uri,
        Some(&admin),
        Some(json!({ "suspended": true, "reason": "Reported fraud, under investigation." })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["organization"]["status"], "suspended");
    assert_eq!(
        body["data"]["suspension_reason"],
        "Reported fraud, under investigation."
    );

    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/projects?organization_id={org}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "members lose access");
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "API keys stop working");
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&admin),
        Some(json!({ "suspended": true, "reason": "again" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "already suspended");

    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&admin),
        Some(json!({ "suspended": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "access returns on reactivation");
    let (_, detail) = call(
        &app,
        Method::GET,
        &format!("/v1/admin/organizations/{org}"),
        Some(&support),
        None,
    )
    .await;
    assert_eq!(detail["data"]["organization"]["status"], "active");
    assert!(detail["data"]["suspension_reason"].is_null());
    assert_eq!(detail["data"]["members"][0]["email"], "owner@example.com");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_suspends_users_and_ends_sessions(pool: PgPool) {
    let app = app(pool.clone());
    let user = register(&app, "user@example.com").await;
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let id_of = |email: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, uuid::Uuid>("SELECT id FROM users WHERE email = $1")
                .bind(email)
                .fetch_one(&pool)
                .await
                .expect("user")
        }
    };
    let (user_id, admin_id) = (
        id_of("user@example.com").await,
        id_of("admin@example.com").await,
    );

    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/users/{admin_id}/suspension"),
        Some(&admin),
        Some(json!({ "suspended": true, "reason": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "can't suspend yourself");
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/users/{user_id}/suspension"),
        Some(&admin),
        Some(json!({ "suspended": true, "reason": "Abuse of the SMS API" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["user"]["status"], "suspended");
    assert_eq!(
        body["data"]["active_sessions"], 0,
        "suspension signs them out"
    );
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&user), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": "user@example.com", "password": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "suspended accounts can't sign in"
    );

    call(
        &app,
        Method::POST,
        &format!("/v1/admin/users/{user_id}/suspension"),
        Some(&admin),
        Some(json!({ "suspended": false })),
    )
    .await;
    let (status, login) = call(
        &app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": "user@example.com", "password": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let fresh = login["data"]["token"].as_str().expect("token").to_owned();
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/users/{user_id}/sessions/revoke"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["ended"], 1);
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&fresh), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_approves_live_access(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org, project) = developer(&app, "dev@example.com", "Live Org").await;
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let uri = format!("/v1/admin/projects/{project}/live-access");

    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&admin),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "unverified organisation");
    sqlx::query("UPDATE organizations SET verification_status = 'verified' WHERE id = $1::uuid")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("verify");
    let (status, body) = call(
        &app,
        Method::POST,
        &uri,
        Some(&admin),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"]["live_enabled_at"].is_string());

    let (status, key) = call(
        &app,
        Method::POST,
        &format!("/v1/projects/{project}/api-keys"),
        Some(&owner),
        Some(json!({ "name": "prod", "environment": "live" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{key}");
    let secret = key["data"]["secret"].as_str().expect("secret").to_owned();
    assert!(secret.starts_with("kv_live_"));
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, list) = call(&app, Method::GET, "/v1/admin/projects", Some(&admin), None).await;
    assert_eq!(list["data"][0]["live_keys"], 1);

    call(
        &app,
        Method::POST,
        &uri,
        Some(&admin),
        Some(json!({ "enabled": false })),
    )
    .await;
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "revoking live access stops live keys"
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_manages_staff(pool: PgPool) {
    let app = app(pool.clone());
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    register(&app, "helper@example.com").await;

    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/admin/staff",
        Some(&admin),
        Some(json!({ "email": "nobody@example.com", "role": "platform_support" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/admin/staff",
        Some(&admin),
        Some(json!({ "email": "Helper@Example.com", "role": "platform_support" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["data"]
            .as_array()
            .expect("staff")
            .iter()
            .any(|s| s["email"] == "helper@example.com" && s["role"] == "platform_support")
    );

    let (_, login) = call(
        &app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": "helper@example.com", "password": "correct horse battery staple" })),
    )
    .await;
    let helper = login["data"]["token"].as_str().expect("token").to_owned();
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/admin/staff",
        Some(&helper),
        Some(json!({ "email": "helper@example.com", "role": "platform_super_admin" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "support can't grant roles");

    let ids: Vec<(String, uuid::Uuid)> = sqlx::query_as("SELECT email, id FROM users")
        .fetch_all(&pool)
        .await
        .expect("ids");
    let id = |e: &str| {
        ids.iter()
            .find(|(x, _)| x == e)
            .map(|(_, i)| *i)
            .expect("id")
    };
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!(
            "/v1/admin/staff/{}/platform_super_admin",
            id("admin@example.com")
        ),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "can't remove your own role");
    // The last super admin can't be removed, whoever asks.
    let err = kivanta_access::revoke_platform_role(
        &pool,
        id("helper@example.com"),
        id("admin@example.com"),
        "platform_super_admin",
    )
    .await;
    assert!(matches!(
        err,
        Err(kivanta_core::Error::PreconditionFailed(_))
    ));
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!(
            "/v1/admin/staff/{}/platform_support",
            id("helper@example.com")
        ),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, Method::GET, "/v1/admin/users", Some(&helper), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "no longer staff");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_searches_audit_log_and_retries_failed_jobs(pool: PgPool) {
    let app = app(pool.clone());
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    developer(&app, "a@example.com", "Audit A").await;
    developer(&app, "b@example.com", "Audit B").await;

    let (status, page) = call(
        &app,
        Method::GET,
        "/v1/admin/audit-logs?action=organization.&limit=1",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["data"]["entries"].as_array().map(Vec::len), Some(1));
    assert!(
        page["data"]["entries"][0]["action"]
            .as_str()
            .expect("action")
            .starts_with("organization.")
    );
    assert!(page["data"]["entries"][0]["organization_name"].is_string());
    let before = page["data"]["next_before"]
        .as_str()
        .expect("cursor")
        .to_owned();
    let (_, older) = call(
        &app,
        Method::GET,
        &format!(
            "/v1/admin/audit-logs?action=organization.&limit=1&before={}",
            before.replace('+', "%2B")
        ),
        Some(&admin),
        None,
    )
    .await;
    assert_ne!(
        older["data"]["entries"][0]["id"],
        page["data"]["entries"][0]["id"]
    );

    sqlx::query("UPDATE outbox_events SET status = 'dead', attempts = 10, last_error = 'smtp timeout' WHERE topic = 'identity.user.registered'")
        .execute(&pool)
        .await
        .expect("kill");
    let (status, dead) = call(
        &app,
        Method::GET,
        "/v1/admin/system/dead-events",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let event = dead["data"][0]["id"].as_str().expect("event").to_owned();
    assert_eq!(dead["data"][0]["last_error"], "smtp timeout");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/system/dead-events/{event}/retry"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/system/dead-events/{event}/retry"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "already back in the queue");
    let state: (String, i32) =
        sqlx::query_as("SELECT status, attempts FROM outbox_events WHERE id = $1::uuid")
            .bind(&event)
            .fetch_one(&pool)
            .await
            .expect("event");
    assert_eq!(state, ("pending".to_owned(), 0));
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn business_profile_editing(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Mama Nalongo Shop").await;
    let uri = format!("/v1/organizations/{org}");

    let (status, body) = call(&app, Method::PATCH, &uri, Some(&owner), Some(json!({ "business_email": "Orders@Nalongo.example", "address": "Plot 9, Kikuubo Lane" }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"]["profile"]["business_email"],
        "orders@nalongo.example"
    );
    assert_eq!(body["data"]["profile"]["address"], "Plot 9, Kikuubo Lane");
    assert_eq!(
        body["data"]["profile"]["category"], "Retail",
        "untouched fields are kept"
    );
    let (status, _) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(&owner),
        Some(json!({ "business_email": "nope" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(&app, Method::PATCH, &uri, Some(&owner), Some(json!({}))).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "nothing to change"
    );
    let (status, body) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(&owner),
        Some(json!({ "name": "Nalongo Traders" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "legal details editable before verification: {body}"
    );

    sqlx::query("UPDATE organizations SET verification_status = 'pending' WHERE id = $1::uuid")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("pending");
    let (status, body) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(&owner),
        Some(json!({ "name": "Another Name" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "locked during verification: {body}"
    );
    let (status, _) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(&owner),
        Some(json!({ "registration_type": "partnership" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(&owner),
        Some(json!({ "business_phone": "+256 772 000 111" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "contact details stay editable");

    let (_, viewer_link) = invite(
        &app,
        &pool,
        &owner,
        &org,
        "viewer@example.com",
        "org_viewer",
    )
    .await;
    let viewer = register(&app, "viewer@example.com").await;
    call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&viewer),
        Some(json!({ "token": viewer_link })),
    )
    .await;
    let (status, _) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(&viewer),
        Some(json!({ "address": "x street" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let fields: Value = sqlx::query_scalar("SELECT metadata->'fields' FROM audit_logs WHERE action = 'organization.updated' ORDER BY occurred_at LIMIT 1")
        .fetch_one(&pool)
        .await
        .expect("audit");
    assert_eq!(fields, json!(["address", "business_email"]));

    let (dev, dev_org, _) = developer(&app, "dev@example.com", "Dev Org").await;
    let (status, _) = call(
        &app,
        Method::PATCH,
        &format!("/v1/organizations/{dev_org}"),
        Some(&dev),
        Some(json!({ "category": "Retail" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "business-only fields"
    );
    let (status, body) = call(
        &app,
        Method::PATCH,
        &format!("/v1/organizations/{dev_org}"),
        Some(&dev),
        Some(json!({ "use_case": "School fees" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["profile"]["use_case"], "School fees");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn business_branches(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    // More branches or members than the free plan allows.
    subscribe(&pool, &org, "scale").await;
    let (other, other_org) = business(&app, "other@example.com", "Other Shop").await;
    let uri = format!("/v1/organizations/{org}/branches");

    let (status, body) = call(&app, Method::POST, &uri, Some(&owner), Some(json!({ "name": "Kikuubo", "location": "Kikuubo Lane, Kampala", "phone": "+256 772 418 093" }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let branch = body["data"]["id"].as_str().expect("id").to_owned();
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&owner),
        Some(json!({ "name": "kikuubo", "location": "Elsewhere" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "active names are unique, case-insensitively"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&owner),
        Some(json!({ "name": "X", "location": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    call(
        &app,
        Method::POST,
        &uri,
        Some(&owner),
        Some(json!({ "name": "Ntinda", "location": "Ntinda Road" })),
    )
    .await;

    let (status, body) = call(
        &app,
        Method::PATCH,
        &format!("{uri}/{branch}"),
        Some(&owner),
        Some(json!({ "name": "Kikuubo Main", "location": "Kikuubo Lane, Kampala" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["name"], "Kikuubo Main");
    assert!(
        body["data"]["phone"].is_null(),
        "phone cleared when omitted"
    );

    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{uri}/{branch}/status"),
        Some(&owner),
        Some(json!({ "status": "archived" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["status"], "archived");
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&owner),
        Some(json!({ "name": "Kikuubo Main", "location": "New site" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "archived names can be reused");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{uri}/{branch}/status"),
        Some(&owner),
        Some(json!({ "status": "active" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "restoring would duplicate an active name"
    );
    let (_, list) = call(&app, Method::GET, &uri, Some(&owner), None).await;
    assert_eq!(list["data"].as_array().map(Vec::len), Some(3));

    // Tenancy and roles.
    let (status, _) = call(&app, Method::GET, &uri, Some(&other), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &app,
        Method::PATCH,
        &format!("/v1/organizations/{other_org}/branches/{branch}"),
        Some(&other),
        Some(json!({ "name": "Steal", "location": "x x" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a branch can't be edited through another business"
    );
    let (_, link) = invite(
        &app,
        &pool,
        &owner,
        &org,
        "viewer@example.com",
        "org_viewer",
    )
    .await;
    let viewer = register(&app, "viewer@example.com").await;
    call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&viewer),
        Some(json!({ "token": link })),
    )
    .await;
    let (status, _) = call(&app, Method::GET, &uri, Some(&viewer), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::POST,
        &uri,
        Some(&viewer),
        Some(json!({ "name": "Nope", "location": "Nowhere" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (dev, dev_org, _) = developer(&app, "dev@example.com", "Dev Org").await;
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{dev_org}/branches"),
        Some(&dev),
        Some(json!({ "name": "HQ", "location": "Kampala" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "branches are for businesses");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn project_settings_and_archiving(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, _org, project) = developer(&app, "dev@example.com", "Acme").await;
    let (other, _, _) = developer(&app, "other@example.com", "Other").await;
    let uri = format!("/v1/projects/{project}");

    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{uri}/api-keys"),
        Some(&owner),
        Some(json!({ "name": "Server", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let secret = body["data"]["secret"].as_str().expect("secret").to_owned();

    let (status, body) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(&owner),
        Some(json!({ "name": "Mezora App", "description": "  School fees  " })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["name"], "Mezora App");
    assert_eq!(body["data"]["description"], "School fees");
    assert_eq!(body["data"]["slug"], "mezora", "slug never changes");

    let (status, _) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(&owner),
        Some(json!({ "name": "X" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(&other),
        Some(json!({ "name": "Stolen" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "other tenants see nothing");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{uri}/status"),
        Some(&other),
        Some(json!({ "status": "archived" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{uri}/status"),
        Some(&owner),
        Some(json!({ "status": "archived" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "archived");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{uri}/status"),
        Some(&owner),
        Some(json!({ "status": "archived" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "already archived");
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "keys of archived projects stop working"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{uri}/api-keys"),
        Some(&owner),
        Some(json!({ "name": "New", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "no new keys while archived");

    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{uri}/status"),
        Some(&owner),
        Some(json!({ "status": "active" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "restoring brings keys back");

    let actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM audit_logs WHERE target_id = $1::uuid")
            .bind(&project)
            .fetch_all(&pool)
            .await
            .expect("audit");
    for a in ["project.updated", "project.archived", "project.restored"] {
        assert!(actions.iter().any(|x| x == a), "{a} audited: {actions:?}");
    }
}

/// Scripted provider: numbers ending in 000 are rejected; status comes from `outcomes`.
#[derive(Default)]
struct FakeProvider {
    outcomes:
        std::sync::Mutex<std::collections::HashMap<String, kivanta_providers::ProviderOutcome>>,
    requests: std::sync::atomic::AtomicUsize,
}

#[async_trait::async_trait]
impl kivanta_providers::MobileMoneyProvider for FakeProvider {
    fn id(&self) -> kivanta_providers::ProviderId {
        kivanta_providers::ProviderId::MtnMomoUg
    }
    async fn request_collection(
        &self,
        request: &kivanta_providers::CollectionRequest,
    ) -> Result<kivanta_providers::CollectionAccepted, kivanta_providers::ProviderError> {
        self.requests
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if request.payer.as_str().ends_with("000") {
            return Err(kivanta_providers::ProviderError::Rejected {
                code: "PAYER_NOT_FOUND".into(),
                message: String::new(),
            });
        }
        Ok(kivanta_providers::CollectionAccepted {
            provider_reference: request.reference.clone(),
        })
    }
    async fn account_holder(
        &self,
        msisdn: &kivanta_providers::Msisdn,
    ) -> Result<Option<kivanta_providers::AccountHolder>, kivanta_providers::ProviderError> {
        Ok(
            (!msisdn.as_str().ends_with("999")).then(|| kivanta_providers::AccountHolder {
                name: "Jane Nakato".into(),
            }),
        )
    }
    async fn collection_status(
        &self,
        reference: &str,
    ) -> Result<kivanta_providers::ProviderOutcome, kivanta_providers::ProviderError> {
        Ok(self
            .outcomes
            .lock()
            .expect("lock")
            .get(reference)
            .cloned()
            .unwrap_or(kivanta_providers::ProviderOutcome::Pending))
    }
    fn verify_callback(
        &self,
        _headers: &axum::http::HeaderMap,
        body: &[u8],
    ) -> Result<kivanta_providers::VerifiedCallback, kivanta_providers::ProviderError> {
        let v: Value = serde_json::from_slice(body)
            .map_err(|_| kivanta_providers::ProviderError::InvalidCallback)?;
        Ok(kivanta_providers::VerifiedCallback {
            reference: v["externalId"].as_str().unwrap_or_default().to_owned(),
            outcome: kivanta_providers::ProviderOutcome::Unknown,
        })
    }
}

fn fake_providers(fake: &std::sync::Arc<FakeProvider>) -> kivanta_payments::engine::Providers {
    let mut providers = kivanta_payments::engine::Providers::default();
    providers.register(kivanta_projects::Environment::Sandbox, fake.clone());
    providers
}

async fn pay(app: &Router, key: &str, idem: Option<&str>, body: Value) -> (StatusCode, Value) {
    let mut req = Request::builder()
        .method(Method::POST)
        .uri("/v1/payments")
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json");
    if let Some(idem) = idem {
        req = req.header("idempotency-key", idem);
    }
    let res = app
        .clone()
        .oneshot(req.body(Body::from(body.to_string())).expect("request"))
        .await
        .expect("response");
    let status = res.status();
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn sandbox_key(app: &Router, token: &str, project: &str) -> String {
    let (status, body) = call(
        app,
        Method::POST,
        &format!("/v1/projects/{project}/api-keys"),
        Some(token),
        Some(json!({ "name": "Server", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["data"]["secret"].as_str().expect("secret").to_owned()
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn payments_lifecycle_with_webhooks(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let (owner, _org, project) = developer(&app, "dev@example.com", "Acme").await;
    let (other, _, other_project) = developer(&app, "other@example.com", "Other").await;
    let key = sandbox_key(&app, &owner, &project).await;
    let other_key = sandbox_key(&app, &other, &other_project).await;

    // Webhook endpoint: https only; the secret is shown once.
    let hooks = format!("/v1/projects/{project}/webhook-endpoints");
    let (status, _) = call(
        &app,
        Method::POST,
        &hooks,
        Some(&owner),
        Some(json!({ "url": "http://example.com/hook", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(
        &app,
        Method::POST,
        &hooks,
        Some(&owner),
        Some(json!({ "url": "https://example.com/hook", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(
        body["data"]["secret"]
            .as_str()
            .expect("secret")
            .starts_with("whsec_")
    );
    let endpoint = body["data"]["endpoint"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let (status, _) = call(&app, Method::GET, &hooks, Some(&other), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "other tenants see nothing");

    let order = json!({ "amount_minor": 5000, "currency": "UGX", "phone": "0772123456", "description": "School fees" });
    let (status, _) = pay(&app, &key, None, order.clone()).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "Idempotency-Key is required"
    );
    let (status, _) = pay(
        &app,
        &key,
        Some("o-1"),
        json!({ "amount_minor": 0, "currency": "KES", "phone": "123", "description": "" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, body) = pay(&app, &key, Some("o-1"), order.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let payment = body["data"]["id"].as_str().expect("id").to_owned();
    assert_eq!(
        body["data"]["status"], "pending",
        "never succeeded straight away"
    );
    assert_eq!(body["data"]["payer"], "256*******456");
    assert_eq!(
        body["data"]["amount"],
        json!({ "amount_minor": 5000, "currency": "UGX" })
    );

    let (status, body) = pay(&app, &key, Some("o-1"), order.clone()).await;
    assert_eq!(status, StatusCode::OK, "replay");
    assert_eq!(body["data"]["id"], payment.as_str());
    assert_eq!(
        fake.requests.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "charged once"
    );
    let (status, _) = pay(&app, &key, Some("o-1"), json!({ "amount_minor": 9000, "currency": "UGX", "phone": "0772123456", "description": "School fees" })).await;
    assert_eq!(status, StatusCode::CONFLICT, "same key, different body");

    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/payments/{payment}"),
        Some(&other_key),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "keys only see their own project's payments"
    );

    // The provider confirms; only the worker's status query makes it succeed.
    fake.outcomes.lock().expect("lock").insert(
        payment.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-123".into(),
        },
    );
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/provider-callbacks/mtn_momo_ug",
        None,
        Some(json!({ "externalId": payment, "status": "SUCCESSFUL" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (status, body) = call(
        &app,
        Method::GET,
        &format!("/v1/payments/{payment}"),
        Some(&key),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["status"], "succeeded");
    assert_eq!(body["data"]["provider_reference"], "FT-123");

    let (status, body) = call(
        &app,
        Method::GET,
        &format!("/v1/projects/{project}/payments/{payment}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let evidence: Vec<&str> = body["data"]["events"]
        .as_array()
        .expect("events")
        .iter()
        .map(|e| e["evidence"].as_str().expect("evidence"))
        .collect();
    assert_eq!(evidence, ["internal", "internal", "provider_status_query"]);

    let (status, body) = call(
        &app,
        Method::GET,
        &format!("{hooks}/{endpoint}/deliveries"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"][0]["event_type"], "payment.succeeded");
    assert_eq!(body["data"][0]["status"], "pending");

    // Rejected by the provider: failed straight away, with a webhook.
    let (status, body) = pay(&app, &key, Some("o-2"), json!({ "amount_minor": 1000, "currency": "UGX", "phone": "0772123000", "description": "Fees" })).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["data"]["status"], "failed");
    assert_eq!(body["data"]["failure_reason"], "payer_not_found");
    assert!(
        body["data"]["failure_message"]
            .as_str()
            .expect("message")
            .contains("isn't registered for mobile money"),
        "{body}"
    );

    // No answer before expiry: expired, then a late confirmation still succeeds.
    let (_, body) = pay(&app, &key, Some("o-3"), json!({ "amount_minor": 2000, "currency": "UGX", "phone": "0772123457", "description": "Fees" })).await;
    let late = body["data"]["id"].as_str().expect("id").to_owned();
    sqlx::query("UPDATE payments SET expires_at = now() - interval '1 minute', next_check_at = now() WHERE id = $1::uuid")
        .bind(&late).execute(&pool).await.expect("expire");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/payments/{late}"),
        Some(&key),
        None,
    )
    .await;
    assert_eq!(body["data"]["status"], "expired");
    fake.outcomes.lock().expect("lock").insert(
        late.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-LATE".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now() WHERE id = $1::uuid")
        .bind(&late)
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/payments/{late}"),
        Some(&key),
        None,
    )
    .await;
    assert_eq!(body["data"]["status"], "succeeded", "late confirmation");

    let (status, body) = call(&app, Method::GET, "/v1/payments", Some(&key), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"].as_array().expect("list").len(), 3);
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/projects/{project}/payments"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let deliveries: i64 = sqlx::query_scalar("SELECT count(*) FROM webhook_deliveries")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(deliveries, 4, "succeeded, failed, expired, late succeeded");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn payments_need_a_configured_provider(pool: PgPool) {
    let app = app(pool);
    let (owner, _org, project) = developer(&app, "dev@example.com", "Acme").await;
    let key = sandbox_key(&app, &owner, &project).await;
    let (status, body) = pay(&app, &key, Some("o-1"), json!({ "amount_minor": 5000, "currency": "UGX", "phone": "0772123456", "description": "Fees" })).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, _) = pay(&app, "kv_test_not-a-real-key", Some("o-2"), json!({})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// Full flow against the real MTN sandbox: API key -> POST /v1/payments -> worker
/// reconciliation -> succeeded. Ignored by default; needs MTN_MOMO_* in `.env`.
#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
#[ignore = "calls the real MTN sandbox"]
async fn payments_against_mtn_sandbox(pool: PgPool) {
    let providers = || kivanta_payments::engine::Providers::from_env();
    let app = app_with(pool.clone(), providers());
    let (owner, _org, project) = developer(&app, "dev@example.com", "Acme").await;
    let key = sandbox_key(&app, &owner, &project).await;
    let (status, body) = pay(&app, &key, Some("sandbox-1"), json!({ "amount_minor": 1500, "currency": "UGX", "phone": "0772123456", "description": "Kivanta sandbox" })).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["status"], "pending", "{body}");
    let id = body["data"]["id"].as_str().expect("id").to_owned();
    let worker = providers();
    for _ in 0..20 {
        sqlx::query("UPDATE payments SET next_check_at = now() WHERE id = $1::uuid")
            .bind(&id)
            .execute(&pool)
            .await
            .expect("due");
        kivanta_payments::engine::reconcile_due(&pool, &worker, 10)
            .await
            .expect("reconcile");
        let (_, body) = call(
            &app,
            Method::GET,
            &format!("/v1/payments/{id}"),
            Some(&key),
            None,
        )
        .await;
        if body["data"]["status"] != "pending" {
            assert_eq!(body["data"]["status"], "succeeded", "{body}");
            assert!(body["data"]["provider_reference"].is_string());
            return;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    panic!("no final status from the sandbox");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn business_payments_links_and_qr(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let (other, other_org) = business(&app, "other@example.com", "Other").await;
    let (dev, dev_org, _) = developer(&app, "dev@example.com", "Acme").await;
    let (_, body) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{org}/branches"),
        Some(&owner),
        Some(json!({ "name": "Kikuubo", "location": "Kampala" })),
    )
    .await;
    let branch = body["data"]["id"].as_str().expect("branch").to_owned();

    // Request a payment from the dashboard.
    let uri = format!("/v1/organizations/{org}/payments");
    let request = |token: String, uri: String, idem: &'static str, body: Value| {
        let app = app.clone();
        async move {
            let req = Request::builder()
                .method(Method::POST)
                .uri(uri)
                .header("authorization", format!("Bearer {token}"))
                .header("idempotency-key", idem)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .expect("request");
            let res = app.oneshot(req).await.expect("response");
            let status = res.status();
            let bytes = res.into_body().collect().await.expect("body").to_bytes();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let order = json!({ "amount_minor": 5000, "phone": "0772123456", "description": "Sugar 2kg", "branch_id": branch });
    let (status, body) = request(owner.clone(), uri.clone(), "r-1", order.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["status"], "pending");
    assert_eq!(
        body["data"]["environment"], "sandbox",
        "test mode until verified"
    );
    assert_eq!(body["data"]["source"], "dashboard");
    let payment = body["data"]["id"].as_str().expect("id").to_owned();
    let (status, _) = request(owner.clone(), uri.clone(), "r-1", order.clone()).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "same submission is not charged twice"
    );
    let (status, _) = request(owner.clone(), uri.clone(), "r-2", json!({ "amount_minor": 5000, "phone": "0772123456", "description": "x", "branch_id": uuid::Uuid::nil() })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "unknown branch");
    let (status, _) = request(
        dev.clone(),
        format!("/v1/organizations/{dev_org}/payments"),
        "r-3",
        order.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "developers use the API");
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("{uri}/{payment}"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    fake.outcomes.lock().expect("lock").insert(
        payment.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-9".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/payment-summary"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["collected_today_minor"], 5000, "{body}");
    assert_eq!(body["data"]["succeeded_today"], 1);
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{uri}?status=succeeded&branch_id={branch}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().expect("list").len(), 1);
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{other_org}/payments"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(
        body["data"].as_array().expect("list").len(),
        0,
        "tenants are isolated"
    );

    // Payment link with a fixed amount, paid through the public checkout.
    let links = format!("/v1/organizations/{org}/payment-links");
    let (status, body) = call(
        &app,
        Method::POST,
        &links,
        Some(&owner),
        Some(json!({ "title": "School fees term 1", "amount_minor": 150000 })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let link_id = body["data"]["id"].as_str().expect("id").to_owned();
    let slug = body["data"]["slug"].as_str().expect("slug").to_owned();
    let (status, body) = call(
        &app,
        Method::GET,
        &format!("/v1/public/payment-links/{slug}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["business_name"], "Shop");
    assert_eq!(body["data"]["test_mode"], true);
    let pay_uri = format!("/v1/public/payment-links/{slug}/payments");
    let (status, body) = call(
        &app,
        Method::POST,
        &pay_uri,
        None,
        Some(json!({ "phone": "0772123458", "amount_minor": 1, "idempotency_key": "k1" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"]["amount"]["amount_minor"], 150000,
        "fixed amount wins"
    );
    let link_payment = body["data"]["id"].as_str().expect("id").to_owned();
    let (status, body) = call(
        &app,
        Method::GET,
        &format!("{pay_uri}/{link_payment}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["status"], "pending");
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("{pay_uri}/{payment}"),
        None,
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a link only shows its own payments"
    );
    call(
        &app,
        Method::POST,
        &format!("{links}/{link_id}/status"),
        Some(&owner),
        Some(json!({ "status": "disabled" })),
    )
    .await;
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/public/payment-links/{slug}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "disabled links stop working");

    // One QR code per branch, open amount.
    let qr = format!("/v1/organizations/{org}/branches/{branch}/qr-link");
    let (status, first) = call(&app, Method::POST, &qr, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (_, second) = call(&app, Method::POST, &qr, Some(&owner), None).await;
    assert_eq!(first["data"]["id"], second["data"]["id"]);
    let qr_slug = first["data"]["slug"].as_str().expect("slug");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/public/payment-links/{qr_slug}/payments"),
        None,
        Some(json!({ "phone": "0772123459", "idempotency_key": "k2" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "open amount needs an amount"
    );
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/public/payment-links/{qr_slug}/payments"),
        None,
        Some(json!({ "phone": "0772123459", "amount_minor": 3000, "idempotency_key": "k2" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = call(&app, Method::POST, &qr, Some(&other), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn invoices_and_reports(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let (other, _) = business(&app, "other@example.com", "Other").await;
    let invoices = format!("/v1/organizations/{org}/invoices");

    let (status, _) = call(
        &app,
        Method::POST,
        &invoices,
        Some(&owner),
        Some(json!({ "customer_name": "A", "items": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(
        &app,
        Method::POST,
        &invoices,
        Some(&owner),
        Some(json!({
            "customer_name": "Nakato Grace",
            "customer_phone": "0772 123 456",
            "items": [
                { "description": "Cement", "quantity": 2, "unit_amount_minor": 35000 },
                { "description": "Delivery", "quantity": 1, "unit_amount_minor": 10000 }
            ],
            "due_date": "2027-01-15"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["number"], 1);
    assert_eq!(body["data"]["total_minor"], 80000);
    assert_eq!(body["data"]["customer_phone"], "256*******456");
    let invoice = body["data"]["id"].as_str().expect("id").to_owned();
    let slug = body["data"]["link_slug"].as_str().expect("slug").to_owned();
    let (_, body) = call(&app, Method::POST, &invoices, Some(&owner), Some(json!({ "customer_name": "Second", "items": [{ "description": "X", "quantity": 1, "unit_amount_minor": 500 }] }))).await;
    assert_eq!(body["data"]["number"], 2, "numbered per business");
    let second = body["data"]["id"].as_str().expect("id").to_owned();
    let second_slug = body["data"]["link_slug"].as_str().expect("slug").to_owned();
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("{invoices}/{invoice}"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The checkout shows the invoice; the amount is the invoice total.
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/public/payment-links/{slug}"),
        None,
        None,
    )
    .await;
    assert_eq!(body["data"]["invoice"]["number"], 1);
    assert_eq!(body["data"]["amount_minor"], 80000);
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/public/payment-links/{slug}/payments"),
        None,
        Some(json!({ "phone": "0772123456", "idempotency_key": "k" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let payment = body["data"]["id"].as_str().expect("id").to_owned();

    // Confirmed by the provider: the invoice is paid and its link closes.
    fake.outcomes.lock().expect("lock").insert(
        payment.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-INV".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{invoices}/{invoice}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["status"], "paid", "{body}");
    assert_eq!(body["data"]["paid_payment_id"], payment.as_str());
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/public/payment-links/{slug}"),
        None,
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "paid invoices can't be paid again"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{invoices}/{invoice}/void"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "paid invoices can't be voided"
    );

    // Voiding closes the link; invoice links can't be re-enabled as plain links.
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{invoices}/{second}/void"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["status"], "void");
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/public/payment-links/{second_slug}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let link_id: uuid::Uuid =
        sqlx::query_scalar("SELECT payment_link_id FROM invoices WHERE id = $1::uuid")
            .bind(&second)
            .fetch_one(&pool)
            .await
            .expect("link");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{org}/payment-links/{link_id}/status"),
        Some(&owner),
        Some(json!({ "status": "active" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Reports: daily totals and CSV.
    let today: String =
        sqlx::query_scalar("SELECT ((now() AT TIME ZONE 'Africa/Kampala')::date)::text")
            .fetch_one(&pool)
            .await
            .expect("today");
    let (status, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/reports/daily?from={today}&to={today}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["days"][0]["collected_minor"], 80000);
    assert_eq!(body["data"]["days"][0]["succeeded_count"], 1);
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/reports/daily?from=2026-01-01&to=2027-12-31"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "at most a year");

    let req = Request::builder()
        .uri(format!(
            "/v1/organizations/{org}/reports/transactions.csv?from={today}&to={today}"
        ))
        .header("authorization", format!("Bearer {owner}"))
        .body(Body::empty())
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    assert_eq!(res.status(), StatusCode::OK);
    assert!(
        res.headers()["content-disposition"]
            .to_str()
            .expect("header")
            .contains("attachment")
    );
    let csv = String::from_utf8(
        res.into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes()
            .to_vec(),
    )
    .expect("utf8");
    assert!(csv.starts_with("created_at,payment_id"));
    assert!(
        csv.contains("\"256*******456\"") && !csv.contains("256772123456"),
        "payers are masked"
    );
    assert!(csv.contains("\"succeeded\""));
}

async fn buy_bundle(
    app: &Router,
    token: &str,
    base: &str,
    idem: &str,
    body: Value,
) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("{base}/credits/purchases"))
        .header("authorization", format!("Bearer {token}"))
        .header("idempotency-key", idem)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    let status = res.status();
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn credits_messages_and_receipts(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let (other, _) = business(&app, "other@example.com", "Other").await;
    let base = format!("/v1/organizations/{org}");

    // Nothing to send with yet.
    let (status, body) = call(
        &app,
        Method::GET,
        &format!("{base}/credits"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["balances"]["sms"], 0);
    assert_eq!(body["data"]["balances"]["environment"], "sandbox");
    assert!(
        !body["data"]["bundles"]
            .as_array()
            .expect("bundles")
            .is_empty()
    );
    let sms = json!({ "channel": "sms", "to": "0772123456", "body": "Hello from the shop" });
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{base}/messages"),
        Some(&owner),
        Some(sms.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "no credits: {body}");
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("{base}/credits"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "other tenants cannot see it");

    // Buy a bundle: credits arrive only once the provider confirms.
    let (status, body) = buy_bundle(
        &app,
        &owner,
        &base,
        "b-0",
        json!({ "bundle": "nope", "phone": "0772123456" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let bundle = json!({ "bundle": "sms_100", "phone": "0772123456" });
    let (status, body) = buy_bundle(&app, &owner, &base, "b-1", bundle.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, again) = buy_bundle(&app, &owner, &base, "b-1", bundle).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "same submission is not charged twice"
    );
    assert_eq!(again["data"]["id"], body["data"]["id"]);
    assert_eq!(body["data"]["status"], "awaiting_payment");
    let purchase = body["data"]["id"].as_str().expect("id").to_owned();
    let payment = body["data"]["payment_id"]
        .as_str()
        .expect("payment")
        .to_owned();
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/credits"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(
        body["data"]["balances"]["sms"], 0,
        "not before confirmation"
    );
    fake.outcomes.lock().expect("lock").insert(
        payment.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-B1".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/credits/purchases/{purchase}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["status"], "credited", "{body}");
    assert_eq!(body["data"]["payment_status"], "succeeded");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/credits"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["balances"]["sms"], 100);
    // A bundle is a payment to Kivanta, not to the business.
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/payments"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().expect("list").len(), 0, "{body}");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/payment-summary"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["collected_today_minor"], 0);

    // Send an SMS: 2 segments use 2 credits.
    let long = json!({ "channel": "sms", "to": "0772123456", "body": "a".repeat(200) });
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{base}/messages"),
        Some(&owner),
        Some(long),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["status"], "queued");
    assert_eq!(body["data"]["credits"], 2);
    assert_eq!(body["data"]["recipient"], "256*******456");
    let message = body["data"]["id"].as_str().expect("id").to_owned();
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/credits"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["balances"]["sms"], 98);

    // The provider refuses it for good: the credits come back.
    let row = kivanta_notifications::messages::claim_due(&pool, 10)
        .await
        .expect("claim");
    assert_eq!(row.len(), 1);
    kivanta_notifications::messages::mark_failed(&pool, &row[0], "refused")
        .await
        .expect("fail");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/credits"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["balances"]["sms"], 100, "refunded");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/messages/{message}"),
        Some(&owner),
        None,
    )
    .await;
    let trail: Vec<_> = body["data"]["events"]
        .as_array()
        .expect("events")
        .iter()
        .map(|e| e["status"].as_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(trail, ["queued", "failed"], "{body}");

    // Sent, then a delivery report from Africa's Talking.
    let (_, body) = call(
        &app,
        Method::POST,
        &format!("{base}/messages"),
        Some(&owner),
        Some(sms.clone()),
    )
    .await;
    let message = body["data"]["id"].as_str().expect("id").to_owned();
    let row = kivanta_notifications::messages::claim_due(&pool, 10)
        .await
        .expect("claim");
    kivanta_notifications::messages::mark_sent(&pool, row[0].id, "africastalking", Some("ATXid_1"))
        .await
        .expect("sent");
    let req = Request::builder()
        .method(Method::POST)
        .uri("/v1/provider-callbacks/africastalking/sms")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(
            "id=ATXid_1&status=Success&phoneNumber=%2B256772123456",
        ))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    assert_eq!(res.status(), StatusCode::OK);
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/messages/{message}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["status"], "delivered", "{body}");

    // Test-mode email only goes to the team.
    let email =
        |to: &str| json!({ "channel": "email", "to": to, "subject": "Hi", "body": "Hello" });
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{base}/messages"),
        Some(&owner),
        Some(email("stranger@example.com")),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Receipts: off by default; on, a successful payment texts the payer.
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/notification-settings"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["sms_receipts"], false);
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/notification-settings"),
        Some(&owner),
        Some(json!({ "sms_receipts": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("{base}/payments"))
        .header("authorization", format!("Bearer {owner}"))
        .header("idempotency-key", "rcpt-1")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "amount_minor": 25000, "phone": "0772999456", "description": "Rice" })
                .to_string(),
        ))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    let body: Value = serde_json::from_slice(&bytes).expect("json");
    let paid = body["data"]["id"].as_str().expect("id").to_owned();
    fake.outcomes.lock().expect("lock").insert(
        paid.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-R1".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/messages"),
        Some(&owner),
        None,
    )
    .await;
    let receipt = body["data"]
        .as_array()
        .expect("list")
        .iter()
        .find(|m| m["source"] == "receipt")
        .cloned()
        .expect("receipt");
    assert_eq!(receipt["payment_id"], paid.as_str());
    assert!(
        receipt["body"]
            .as_str()
            .unwrap_or_default()
            .contains("UGX 25,000"),
        "{receipt}"
    );
    assert!(
        receipt["body"]
            .as_str()
            .unwrap_or_default()
            .contains("FT-R1")
    );

    // Ledger: purchase, the two messages, the refund, the receipt.
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/credits/transactions"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().expect("ledger").len(), 5, "{body}");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn developer_messages_api(pool: PgPool) {
    let app = app_with(pool.clone(), kivanta_payments::engine::Providers::default());
    let (token, org, project) = developer(&app, "dev@example.com", "Acme").await;
    let key = sandbox_key(&app, &token, &project).await;
    let send = |body: Value| {
        let app = app.clone();
        let key = key.clone();
        async move {
            let req = Request::builder()
                .method(Method::POST)
                .uri("/v1/messages")
                .header("authorization", format!("Bearer {key}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .expect("request");
            let res = app.oneshot(req).await.expect("response");
            let status = res.status();
            let bytes = res.into_body().collect().await.expect("body").to_bytes();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let sms = json!({ "channel": "sms", "to": "+256772123456", "body": "Your code is 1234" });
    let (status, _) = send(sms.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT, "no credits yet");
    sqlx::query("INSERT INTO credit_accounts (organization_id, environment, kind, balance) VALUES ($1::uuid, 'sandbox', 'sms', 5)")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("credits");
    let (status, body) = send(sms).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["environment"], "sandbox");
    assert_eq!(body["data"]["source"], "api");
    let id = body["data"]["id"].as_str().expect("id").to_owned();
    let req = Request::builder()
        .uri(format!("/v1/messages/{id}"))
        .header("authorization", format!("Bearer {key}"))
        .body(Body::empty())
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    assert_eq!(res.status(), StatusCode::OK);
    let (status, body) = send(json!({ "channel": "sms", "to": "12345", "body": "" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    // The dashboard lists it with the project.
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/messages?project_id={project}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().expect("list").len(), 1, "{body}");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_payments_webhooks_and_credits(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let admin = staff(&app, &pool, "admin@kivanta.test", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@kivanta.test", "platform_support").await;
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;

    // A business payment that stays pending, and a bundle purchase that succeeds.
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/v1/organizations/{org}/payments"))
        .header("authorization", format!("Bearer {owner}"))
        .header("idempotency-key", "c-1")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "amount_minor": 7000, "phone": "0772123456", "description": "Soap" })
                .to_string(),
        ))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    let pending: Value = serde_json::from_slice(&bytes).expect("json");
    let pending = pending["data"]["id"].as_str().expect("id").to_owned();
    let (_, bought) = buy_bundle(
        &app,
        &owner,
        &format!("/v1/organizations/{org}"),
        "cb-1",
        json!({ "bundle": "sms_500", "phone": "0772123456" }),
    )
    .await;
    let bundle_payment = bought["data"]["payment_id"]
        .as_str()
        .expect("payment")
        .to_owned();
    fake.outcomes.lock().expect("lock").insert(
        bundle_payment.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-C1".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");

    // Ordinary users can't see Control.
    let (status, _) = call(&app, Method::GET, "/v1/admin/payments", Some(&owner), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Transactions across the platform, filterable, with the organisation name.
    let (status, body) = call(
        &app,
        Method::GET,
        "/v1/admin/payments",
        Some(&support),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"].as_array().expect("list").len(), 2);
    assert_eq!(body["data"][0]["organization_name"], "Shop");
    let (_, body) = call(
        &app,
        Method::GET,
        "/v1/admin/payments?source=bundle&status=succeeded",
        Some(&support),
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().expect("list").len(), 1, "{body}");
    let (_, body) = call(
        &app,
        Method::GET,
        "/v1/admin/payments?reference=FT-C1",
        Some(&support),
        None,
    )
    .await;
    assert_eq!(body["data"][0]["id"], bundle_payment.as_str());
    let (status, body) = call(
        &app,
        Method::GET,
        &format!("/v1/admin/payments/{bundle_payment}"),
        Some(&support),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !body["data"]["events"]
            .as_array()
            .expect("events")
            .is_empty()
    );

    // Re-check: staff with system access only, and only open payments.
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/payments/{pending}/recheck"),
        Some(&support),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "support is read-only");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/payments/{pending}/recheck"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/payments/{bundle_payment}/recheck"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "already succeeded");

    // Providers: health counted from real payments.
    let (status, body) = call(&app, Method::GET, "/v1/admin/providers", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let health = &body["data"]["health"][0];
    assert_eq!(health["total"], 2);
    assert_eq!(health["succeeded"], 1);
    assert_eq!(health["open"], 1);
    assert!(
        body["data"]["connections"]
            .as_array()
            .expect("connections")
            .iter()
            .any(|c| c["provider"] == "airtel_money_ug" && c["configured"] == false)
    );
    assert!(!body.to_string().contains("api_key"), "never secrets");

    // Credits: sold, outstanding and revenue.
    let (_, body) = call(&app, Method::GET, "/v1/admin/credits", Some(&admin), None).await;
    let sms = body["data"]["totals"]
        .as_array()
        .expect("totals")
        .iter()
        .find(|t| t["environment"] == "sandbox" && t["kind"] == "sms")
        .cloned()
        .expect("sms");
    assert_eq!(sms["purchased"], 500);
    assert_eq!(sms["outstanding"], 500);
    assert_eq!(body["data"]["purchases"][0]["status"], "credited");

    // Webhooks and notifications load; a delivery that isn't failed can't be resent.
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/admin/webhooks/endpoints",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/admin/webhooks/failed-deliveries",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::POST,
        &format!(
            "/v1/admin/webhooks/deliveries/{}/redeliver",
            uuid::Uuid::nil()
        ),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/admin/notifications",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn billing_plans_invoices_and_payment(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let live = || {
        let mut p = kivanta_payments::engine::Providers::default();
        p.register(kivanta_projects::Environment::Live, fake.clone());
        p
    };
    let providers = live();
    let app = app_with(pool.clone(), live());
    let admin = staff(&app, &pool, "admin@kivanta.test", "platform_super_admin").await;
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let base = format!("/v1/organizations/{org}/billing");

    // Every organisation starts on the free plan. Test mode: nothing is invoiced.
    let (status, body) = call(&app, Method::GET, &base, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["billed"], false);
    assert_eq!(body["data"]["plan"]["plan_code"], "starter");
    assert_eq!(body["data"]["plan"]["monthly_amount_minor"], 0);
    assert_eq!(body["data"]["plan"]["collection_fee_bps"], 300);
    let plans: Vec<&str> = body["data"]["plans"]
        .as_array()
        .expect("plans")
        .iter()
        .map(|p| p["code"].as_str().expect("code"))
        .collect();
    assert_eq!(
        plans,
        vec!["starter", "growth", "scale"],
        "enterprise is set by staff"
    );
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/subscription"),
        Some(&owner),
        Some(json!({ "plan": "nope" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    for plan in ["enterprise", "growth"] {
        let (status, _) = call(
            &app,
            Method::PUT,
            &format!("{base}/subscription"),
            Some(&owner),
            Some(json!({ "plan": plan })),
        )
        .await;
        assert_eq!(
            status,
            if plan == "enterprise" {
                StatusCode::UNPROCESSABLE_ENTITY
            } else {
                StatusCode::OK
            },
            "{plan}"
        );
    }
    let (_, body) = call(&app, Method::GET, &base, Some(&owner), None).await;
    assert_eq!(body["data"]["plan"]["plan_code"], "growth");
    assert_eq!(
        body["data"]["invoices"].as_array().expect("invoices").len(),
        0,
        "test mode is free"
    );
    // Back to starter (a downgrade waits for next month), then cancel the downgrade.
    for plan in ["starter", "growth"] {
        call(
            &app,
            Method::PUT,
            &format!("{base}/subscription"),
            Some(&owner),
            Some(json!({ "plan": plan })),
        )
        .await;
    }
    let (_, body) = call(&app, Method::GET, &base, Some(&owner), None).await;
    assert!(
        body["data"]["plan"]["pending_plan_code"].is_null(),
        "{body}"
    );

    // A verified organisation on the free plan is never invoiced.
    sqlx::query("UPDATE organizations SET verification_status = 'verified' WHERE id = $1::uuid")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("verify");
    let today = kivanta_payments::billing::kampala_today();
    sqlx::query("UPDATE subscriptions SET plan_code = 'starter' WHERE organization_id = $1::uuid")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("starter");
    assert_eq!(
        kivanta_payments::billing::issue_due(&pool, today)
            .await
            .expect("issue"),
        0,
        "starter is free"
    );
    assert_eq!(
        kivanta_payments::billing::issue_due(&pool, today + chrono::Duration::days(40))
            .await
            .expect("issue"),
        0,
        "starter is never invoiced"
    );

    // Upgrading a live organisation: quoted first, then waits for payment of
    // an upgrade invoice for the rest of the month.
    let (status, body) = call(
        &app,
        Method::GET,
        &format!("{base}/quote?plan=growth"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["applies"], "after_payment");
    assert_eq!(
        body["data"]["due_now_minor"].as_i64().expect("due"),
        kivanta_payments::billing::prorate(49_000, today)
    );
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/subscription"),
        Some(&owner),
        Some(json!({ "plan": "growth" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"]["plan"]["plan_code"], "starter",
        "not until paid"
    );
    assert_eq!(body["data"]["pending_upgrade"]["upgrade_to"], "growth");
    assert_eq!(
        kivanta_payments::billing::issue_due(&pool, today)
            .await
            .expect("issue"),
        0,
        "the month waits for the upgrade"
    );
    let (_, body) = call(&app, Method::GET, &base, Some(&owner), None).await;
    let invoice = body["data"]["invoices"][0].clone();
    assert_eq!(invoice["status"], "open");
    assert_eq!(invoice["kind"], "upgrade");
    assert_eq!(
        invoice["amount_minor"].as_i64().expect("amount"),
        kivanta_payments::billing::prorate(49_000, today)
    );
    let lines: Vec<(String, i64)> =
        sqlx::query_as("SELECT kind, amount_minor FROM billing_invoice_lines ORDER BY position")
            .fetch_all(&pool)
            .await
            .expect("lines");
    assert_eq!(
        lines,
        vec![(
            "plan".to_owned(),
            kivanta_payments::billing::prorate(49_000, today)
        )]
    );
    let invoice_id = invoice["id"].as_str().expect("id").to_owned();

    // Pay: not paid until the provider confirms; no second attempt while one waits.
    let pay = |idem: &'static str| {
        let app = app.clone();
        let owner = owner.clone();
        let uri = format!("{base}/invoices/{invoice_id}/pay");
        async move {
            let req = Request::builder()
                .method(Method::POST)
                .uri(uri)
                .header("authorization", format!("Bearer {owner}"))
                .header("idempotency-key", idem)
                .header("content-type", "application/json")
                .body(Body::from(json!({ "phone": "0772123456" }).to_string()))
                .expect("request");
            let res = app.oneshot(req).await.expect("response");
            let status = res.status();
            let bytes = res.into_body().collect().await.expect("body").to_bytes();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let (status, body) = pay("bill-1").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "open");
    assert_eq!(body["data"]["payment_status"], "pending");
    let (status, _) = pay("bill-2").await;
    assert_eq!(status, StatusCode::CONFLICT, "one attempt at a time");
    let payment = body["data"]["payment_id"]
        .as_str()
        .expect("payment")
        .to_owned();
    fake.outcomes.lock().expect("lock").insert(
        payment.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-K1".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/invoices/{invoice_id}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["status"], "paid", "{body}");
    let (_, body) = call(&app, Method::GET, &base, Some(&owner), None).await;
    assert_eq!(
        body["data"]["plan"]["plan_code"], "growth",
        "paid: upgraded"
    );
    assert!(body["data"]["pending_upgrade"].is_null());
    // Kivanta's fee is not the business's revenue.
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/payments"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().expect("list").len(), 0);

    // Control sees it; paid invoices can't be voided.
    let (status, body) = call(&app, Method::GET, "/v1/admin/billing", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["subscriptions"][0]["active"], 1);
    assert_eq!(body["data"]["invoices"][0]["organization_name"], "Shop");
    assert!(
        body["data"]["paid_this_month_minor"]
            .as_i64()
            .expect("paid")
            > 0
    );
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/billing/invoices/{invoice_id}/void"),
        Some(&admin),
        Some(json!({ "reason": "Goodwill" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(&app, Method::GET, "/v1/admin/billing", Some(&owner), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Upgrading again this month: only the difference for the days left is due.
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/subscription"),
        Some(&owner),
        Some(json!({ "plan": "scale" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["plan"]["plan_code"], "growth");
    assert_eq!(
        body["data"]["pending_upgrade"]["amount_minor"]
            .as_i64()
            .expect("amount"),
        kivanta_payments::billing::prorate(150_000, today)
    );
    // It can be dropped, once.
    let upgrade = format!("{base}/upgrade");
    let (status, body) = call(&app, Method::DELETE, &upgrade, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"]["pending_upgrade"].is_null());
    let (status, _) = call(&app, Method::DELETE, &upgrade, Some(&owner), None).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // An upgrade left unpaid lapses at the end of its month; the old plan is
    // invoiced as usual.
    call(
        &app,
        Method::PUT,
        &format!("{base}/subscription"),
        Some(&owner),
        Some(json!({ "plan": "scale" })),
    )
    .await;
    let first_of_next = {
        use chrono::Datelike;
        let d = today.with_day(1).expect("first") + chrono::Duration::days(32);
        d.with_day(1).expect("first")
    };
    // A nudge a few days before it lapses (once).
    let month_end = first_of_next - chrono::Duration::days(1);
    let nudged = today < month_end;
    if nudged {
        for _ in 0..2 {
            kivanta_payments::overdue::run(&pool, month_end)
                .await
                .expect("overdue");
        }
    }
    assert_eq!(
        kivanta_payments::billing::issue_due(&pool, first_of_next)
            .await
            .expect("issue"),
        1
    );
    let (plan, amount): (String, i64) = sqlx::query_as(
        "SELECT plan_code, amount_minor FROM billing_invoices WHERE kind = 'monthly'
          ORDER BY period_start DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .expect("invoice");
    assert_eq!((plan.as_str(), amount), ("growth", 49_000));
    let lapsed: String = sqlx::query_scalar(
        "SELECT status FROM billing_invoices WHERE kind = 'upgrade' ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .expect("lapsed");
    assert_eq!(lapsed, "void");
    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT payload->>'kind' FROM outbox_events WHERE topic = 'billing.invoice.reminder_due'
          AND payload->>'kind' LIKE 'upgrade%' ORDER BY created_at",
    )
    .fetch_all(&pool)
    .await
    .expect("kinds");
    let expected = if nudged {
        vec!["upgrade_reminder", "upgrade_lapsed"]
    } else {
        vec!["upgrade_lapsed"]
    };
    assert_eq!(kinds, expected, "a nudge, then the lapse");
    let lapsed_id: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM billing_invoices WHERE kind = 'upgrade' ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .expect("id");
    let email = kivanta_payments::overdue::reminder_email(
        &pool,
        lapsed_id,
        kivanta_payments::overdue::ReminderKind::UpgradeLapsed,
    )
    .await
    .expect("email")
    .expect("applies");
    assert_eq!(email.current_plan_name, "Growth");

    // Cancelling moves to the free plan from next month; nothing is deleted.
    let (status, body) = call(
        &app,
        Method::DELETE,
        &format!("{base}/subscription"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["plan"]["plan_code"], "growth");
    assert_eq!(body["data"]["plan"]["pending_plan_code"], "starter");
    let changes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM plan_changes")
        .fetch_one(&pool)
        .await
        .expect("changes");
    assert_eq!(changes, 2, "growth (test mode), then growth once paid");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn risk_flags_are_raised_once_and_reviewed(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let app = app_with(pool.clone(), fake_providers(&fake));
    let admin = staff(&app, &pool, "admin@kivanta.test", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@kivanta.test", "platform_support").await;
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;

    // Six payments to one number that the provider refuses (numbers ending 000).
    for i in 0..6 {
        let req = Request::builder()
            .method(Method::POST)
            .uri(format!("/v1/organizations/{org}/payments"))
            .header("authorization", format!("Bearer {owner}"))
            .header("idempotency-key", format!("risk-{i}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({ "amount_minor": 1000, "phone": "0772123000", "description": "x" })
                    .to_string(),
            ))
            .expect("request");
        let res = app.clone().oneshot(req).await.expect("response");
        assert_eq!(res.status(), StatusCode::CREATED);
    }
    // And one large live payment (inserted directly: live needs a verified business).
    sqlx::query("UPDATE payments SET environment = 'live', amount_minor = 6000000 WHERE id = (SELECT id FROM payments LIMIT 1)")
        .execute(&pool).await.expect("large");

    assert_eq!(
        kivanta_payments::risk::scan(&pool).await.expect("scan"),
        2,
        "failures + large"
    );
    assert_eq!(
        kivanta_payments::risk::scan(&pool).await.expect("scan"),
        0,
        "raised once"
    );

    let (status, body) = call(&app, Method::GET, "/v1/admin/risk", Some(&support), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["open"], 2);
    let flag = body["data"]["flags"]
        .as_array()
        .expect("flags")
        .iter()
        .find(|f| f["rule"] == "large_payment")
        .cloned()
        .expect("large");
    assert_eq!(flag["organization_name"], "Shop");
    assert!(
        flag["payer"]
            .as_str()
            .expect("payer")
            .starts_with("256*******")
    );
    let id = flag["id"].as_str().expect("id").to_owned();

    let review =
        json!({ "decision": "confirmed", "note": "Called the business; legitimate bulk order." });
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/risk/{id}/review"),
        Some(&support),
        Some(review.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "support is read-only");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/risk/{id}/review"),
        Some(&admin),
        Some(json!({ "decision": "open", "note": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/risk/{id}/review"),
        Some(&admin),
        Some(review.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/risk/{id}/review"),
        Some(&admin),
        Some(review),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "reviewed once");
    let (_, body) = call(
        &app,
        Method::GET,
        "/v1/admin/risk?status=confirmed",
        Some(&admin),
        None,
    )
    .await;
    assert!(
        body["data"]["flags"][0]["reviewed_by_name"].is_string(),
        "{body}"
    );
    let (status, _) = call(&app, Method::GET, "/v1/admin/risk", Some(&owner), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn request_logs_and_usage(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let app = app_with(pool.clone(), fake_providers(&fake));
    let (token, org, project) = developer(&app, "dev@example.com", "Acme").await;
    let (other, _, _) = developer(&app, "other@example.com", "Other").await;
    let key = sandbox_key(&app, &token, &project).await;
    let (status, _) = pay(&app, &key, Some("u-1"), json!({ "amount_minor": 5000, "currency": "UGX", "phone": "0772123456", "description": "x" })).await;
    assert_eq!(status, StatusCode::CREATED);
    let req = Request::builder()
        .uri(format!("/v1/payments/{}", uuid::Uuid::nil()))
        .header("authorization", format!("Bearer {key}"))
        .body(Body::empty())
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    // Session requests are not API-key requests and are not logged.
    call(&app, Method::GET, "/v1/me", Some(&token), None).await;
    // Logs are written in the background.
    let mut logs = Value::Null;
    for _ in 0..50 {
        let (_, body) = call(
            &app,
            Method::GET,
            &format!("/v1/projects/{project}/request-logs"),
            Some(&token),
            None,
        )
        .await;
        if body["data"].as_array().map_or(0, Vec::len) >= 2 {
            logs = body;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let rows = logs["data"].as_array().expect("logs");
    assert_eq!(rows.len(), 2, "{logs}");
    assert_eq!(
        rows[0]["route"], "/v1/payments/{payment_id}",
        "no ids stored"
    );
    assert_eq!(rows[0]["status"], 404);
    assert_eq!(rows[1]["route"], "/v1/payments");
    assert_eq!(rows[1]["method"], "POST");
    assert!(!logs.to_string().contains(&key), "never the key");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/projects/{project}/request-logs?outcome=client_error"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().expect("logs").len(), 1);
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/projects/{project}/request-logs"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/usage"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["requests"], 2);
    assert_eq!(body["data"][0]["failed_requests"], 1);
    assert_eq!(body["data"][0]["payments"], 1);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn webhook_secrets_are_encrypted_and_rotate(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let app = app_with(pool.clone(), fake_providers(&fake));
    let (owner, _, project) = developer(&app, "dev@example.com", "Acme").await;
    let (other, _, _) = developer(&app, "other@example.com", "Other").await;
    let key = kivanta_webhooks::SecretsKey::new(&TEST_WEBHOOK_KEY);
    let hooks = format!("/v1/projects/{project}/webhook-endpoints");
    let (status, body) = call(
        &app,
        Method::POST,
        &hooks,
        Some(&owner),
        Some(json!({ "url": "https://example.com/hook", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let first = body["data"]["secret"].as_str().expect("secret").to_owned();
    let id: uuid::Uuid = body["data"]["endpoint"]["id"]
        .as_str()
        .expect("id")
        .parse()
        .expect("uuid");
    assert!(body["data"]["endpoint"]["secret_rotated_at"].is_null());

    type Row = (Option<String>, Option<Vec<u8>>, Option<Vec<u8>>);
    let stored = |pool: PgPool| async move {
        sqlx::query_as::<_, Row>(
            "SELECT secret, secret_sealed, previous_secret_sealed FROM webhook_endpoints WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .expect("row")
    };
    let (clear, sealed, previous) = stored(pool.clone()).await;
    assert!(clear.is_none(), "never stored in clear");
    let sealed = sealed.expect("sealed");
    assert!(!sealed.windows(first.len()).any(|w| w == first.as_bytes()));
    assert_eq!(
        key.open(id.as_bytes(), &sealed).as_deref(),
        Ok(first.as_str())
    );
    assert!(previous.is_none());

    // Rotation: validated, tenant-scoped, and the old secret keeps signing for the overlap.
    let rotate = format!("{hooks}/{id}/rotate-secret");
    for hours in [-1, 73] {
        let (status, _) = call(
            &app,
            Method::POST,
            &rotate,
            Some(&owner),
            Some(json!({ "previous_secret_valid_hours": hours })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{hours}");
    }
    let (status, _) = call(
        &app,
        Method::POST,
        &rotate,
        Some(&other),
        Some(json!({ "previous_secret_valid_hours": 24 })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = call(
        &app,
        Method::POST,
        &rotate,
        Some(&owner),
        Some(json!({ "previous_secret_valid_hours": 24 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let second = body["data"]["secret"].as_str().expect("secret").to_owned();
    assert_ne!(first, second);
    assert!(second.starts_with("whsec_"));
    assert!(body["data"]["endpoint"]["secret_rotated_at"].is_string());
    assert!(body["data"]["endpoint"]["previous_secret_expires_at"].is_string());
    let (_, sealed, previous) = stored(pool.clone()).await;
    assert_eq!(
        key.open(id.as_bytes(), &sealed.expect("sealed")).as_deref(),
        Ok(second.as_str())
    );
    assert_eq!(
        key.open(id.as_bytes(), &previous.expect("previous"))
            .as_deref(),
        Ok(first.as_str())
    );

    // Rotating with no overlap drops the previous secret at once.
    let (status, body) = call(
        &app,
        Method::POST,
        &rotate,
        Some(&owner),
        Some(json!({ "previous_secret_valid_hours": 0 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"]["endpoint"]["previous_secret_expires_at"].is_null());
    let (_, _, previous) = stored(pool.clone()).await;
    assert!(previous.is_none());
    let rotations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'webhook_endpoint.secret_rotated'",
    )
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(rotations, 2);

    // Secrets stored in clear before encryption existed are sealed at startup.
    sqlx::query(
        "UPDATE webhook_endpoints SET secret = 'whsec_legacy', secret_sealed = NULL WHERE id = $1",
    )
    .bind(id)
    .execute(&pool)
    .await
    .expect("legacy");
    assert_eq!(
        kivanta_payments::endpoints::seal_legacy_secrets(&pool, &key)
            .await
            .expect("seal"),
        1
    );
    let (clear, sealed, _) = stored(pool.clone()).await;
    assert!(clear.is_none());
    assert_eq!(
        key.open(id.as_bytes(), &sealed.expect("sealed")).as_deref(),
        Ok("whsec_legacy")
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn provider_credentials_from_control(pool: PgPool) {
    let app = app(pool.clone());
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@example.com", "platform_support").await;
    let mtn = "/v1/admin/providers/mtn_momo_ug/sandbox/credentials";
    let good = json!({
        "api_user": "6f1c0d6e-0000-4000-8000-000000000001",
        "target_environment": "sandbox",
        "subscription_key": "sub-secret-123",
        "api_key": "api-secret-456",
    });

    // Super admins only.
    let (status, _) = call(&app, Method::PUT, mtn, Some(&support), Some(good.clone())).await;
    assert!(
        status == StatusCode::NOT_FOUND || status == StatusCode::FORBIDDEN,
        "{status}"
    );

    // Validation: target must match the environment; secrets required the first time;
    // fields of another provider are refused.
    for bad in [
        json!({ "api_user": "u", "target_environment": "mtnuganda", "subscription_key": "s", "api_key": "k" }),
        json!({ "api_user": "u", "target_environment": "sandbox", "api_key": "k" }),
        json!({ "api_user": "u", "target_environment": "sandbox", "subscription_key": "s", "api_key": "k", "username": "x" }),
    ] {
        let (status, body) = call(&app, Method::PUT, mtn, Some(&admin), Some(bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let (status, body) = call(
        &app,
        Method::PUT,
        "/v1/admin/providers/africastalking/live/credentials",
        Some(&admin),
        Some(json!({ "username": "sandbox", "api_key": "k" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let (status, body) = call(&app, Method::PUT, mtn, Some(&admin), Some(good.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["changed"].as_array().map(Vec::len), Some(4));
    let (status, body) = call(
        &app,
        Method::PUT,
        "/v1/admin/providers/africastalking/sandbox/credentials",
        Some(&admin),
        Some(json!({ "username": "sandbox", "api_key": "at-secret-789", "sender_id": "KIVANTA" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Secrets are never stored in clear nor returned.
    let raw: Vec<(Value, Vec<u8>)> =
        sqlx::query_as("SELECT settings, secrets_sealed FROM provider_credentials")
            .fetch_all(&pool)
            .await
            .expect("rows");
    assert_eq!(raw.len(), 2);
    for (settings, sealed) in &raw {
        for secret in ["sub-secret-123", "api-secret-456", "at-secret-789"] {
            assert!(!settings.to_string().contains(secret));
            assert!(!sealed.windows(secret.len()).any(|w| w == secret.as_bytes()));
        }
    }
    let (status, overview) =
        call(&app, Method::GET, "/v1/admin/providers", Some(&admin), None).await;
    assert_eq!(status, StatusCode::OK, "{overview}");
    let text = overview.to_string();
    for secret in ["sub-secret-123", "api-secret-456", "at-secret-789"] {
        assert!(!text.contains(secret), "secret leaked in overview");
    }
    let row = overview["data"]["connections"]
        .as_array()
        .expect("connections")
        .iter()
        .find(|c| c["provider"] == "mtn_momo_ug" && c["environment"] == "sandbox")
        .expect("mtn sandbox")
        .clone();
    assert_eq!(row["source"], "control");
    assert_eq!(row["configured"], true);
    assert_eq!(row["updated_by"], "admin@example.com");
    assert_eq!(row["settings"]["target_environment"], "sandbox");

    // Updating without secrets keeps them; only changed field names are audited.
    let (status, body) = call(
        &app,
        Method::PUT,
        mtn,
        Some(&admin),
        Some(json!({ "api_user": "6f1c0d6e-0000-4000-8000-000000000002", "target_environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["changed"], json!(["api_user"]));
    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_logs WHERE action = 'provider_credentials.saved'",
    )
    .fetch_all(&pool)
    .await
    .expect("audit");
    assert_eq!(audits.len(), 3);
    assert!(!audits.iter().any(|a| a.to_string().contains("secret-")));

    // The registry the API and worker use picks the stored credentials up.
    let key = kivanta_webhooks::SecretsKey::new(&TEST_WEBHOOK_KEY);
    let registry = kivanta_payments::provider_credentials::ProviderRegistry::new(key.clone());
    assert!(registry.refresh(&pool).await.expect("refresh"));
    assert!(
        !registry.refresh(&pool).await.expect("refresh"),
        "unchanged"
    );
    assert!(
        registry
            .payments()
            .router(kivanta_projects::Environment::Sandbox)
            .provider(kivanta_providers::ProviderId::MtnMomoUg)
            .is_some()
    );
    assert!(registry.snapshot().sms_sandbox.is_some());
    let configs = kivanta_payments::provider_credentials::load(&pool, &key)
        .await
        .expect("load");
    let mtn_config = configs.mtn_sandbox.expect("mtn");
    assert_eq!(mtn_config.api_key, "api-secret-456", "kept");
    assert_eq!(mtn_config.api_user, "6f1c0d6e-0000-4000-8000-000000000002");
    assert_eq!(mtn_config.base_url, "https://sandbox.momodeveloper.mtn.com");

    // A different key cannot read them; the slot stays empty rather than guessing.
    let other = kivanta_payments::provider_credentials::load(
        &pool,
        &kivanta_webhooks::SecretsKey::new(&[1; 32]),
    )
    .await
    .expect("load");
    assert!(other.sms_sandbox.is_none());

    // Removing returns to the environment file and changes the registry.
    let (status, _) = call(&app, Method::DELETE, mtn, Some(&admin), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, Method::DELETE, mtn, Some(&admin), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(registry.refresh(&pool).await.expect("refresh"));
    let (_, overview) = call(&app, Method::GET, "/v1/admin/providers", Some(&admin), None).await;
    let row = overview["data"]["connections"]
        .as_array()
        .expect("connections")
        .iter()
        .find(|c| c["provider"] == "mtn_momo_ug" && c["environment"] == "sandbox")
        .expect("mtn sandbox")
        .clone();
    assert_ne!(row["source"], "control");
    let removed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'provider_credentials.removed'",
    )
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(removed, 1);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn overdue_invoices_remind_then_pause_live_payments(pool: PgPool) {
    use kivanta_payments::overdue;
    let fake = std::sync::Arc::new(FakeProvider::default());
    let live = || {
        let mut p = kivanta_payments::engine::Providers::default();
        p.register(kivanta_projects::Environment::Live, fake.clone());
        p
    };
    let providers = live();
    let app = app_with(pool.clone(), live());
    let admin = staff(&app, &pool, "admin@kivanta.test", "platform_super_admin").await;
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let base = format!("/v1/organizations/{org}/billing");
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/subscription"),
        Some(&owner),
        Some(json!({ "plan": "growth" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    sqlx::query("UPDATE organizations SET verification_status = 'verified' WHERE id = $1::uuid")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("verify");
    let today = kivanta_payments::billing::kampala_today();
    kivanta_payments::billing::issue_due(&pool, today)
        .await
        .expect("issue");
    let (invoice_id, due): (uuid::Uuid, chrono::NaiveDate) =
        sqlx::query_as("SELECT id, due_date FROM billing_invoices")
            .fetch_one(&pool)
            .await
            .expect("invoice");
    let days = chrono::Duration::days;

    // One email per stage, never repeated.
    let reminders = |pool: PgPool| async move {
        sqlx::query_scalar::<_, String>(
            "SELECT payload->>'kind' FROM outbox_events WHERE topic = 'billing.invoice.reminder_due' ORDER BY created_at",
        )
        .fetch_all(&pool)
        .await
        .expect("events")
    };
    for (day, expected) in [
        (today, 1),
        (today, 0),
        (due - days(2), 1),
        (due - days(1), 0),
        (due + days(1), 1),
        (due + days(7), 1),
        (due + days(8), 0),
    ] {
        let summary = overdue::run(&pool, day).await.expect("run");
        assert_eq!(summary.reminders, expected, "{day}");
        assert_eq!(summary.held, 0);
    }
    assert_eq!(
        reminders(pool.clone()).await,
        ["issued", "due_soon", "overdue", "final_notice"]
    );
    let email = overdue::reminder_email(&pool, invoice_id, overdue::ReminderKind::Overdue)
        .await
        .expect("email")
        .expect("open");
    assert_eq!(email.recipients.len(), 1);
    assert_eq!(email.organization_name, "Shop");

    // Live payments still work before the hold.
    let request = |idem: &'static str| {
        let app = app.clone();
        let owner = owner.clone();
        let uri = format!("/v1/organizations/{org}/payments");
        async move {
            let req = Request::builder()
                .method(Method::POST)
                .uri(uri)
                .header("authorization", format!("Bearer {owner}"))
                .header("idempotency-key", idem)
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "amount_minor": 5000, "currency": "UGX", "phone": "0772123456", "description": "Sugar" })
                        .to_string(),
                ))
                .expect("request");
            let res = app.oneshot(req).await.expect("response");
            let status = res.status();
            let bytes = res.into_body().collect().await.expect("body").to_bytes();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let (status, body) = request("sale-1").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // 14 days past due: live payments pause, once, with an email and an audit entry.
    let summary = overdue::run(&pool, due + days(14)).await.expect("run");
    assert_eq!((summary.held, summary.reminders), (1, 1));
    assert_eq!(
        overdue::run(&pool, due + days(15)).await.expect("run").held,
        0
    );
    assert_eq!(
        reminders(pool.clone()).await.last().map(String::as_str),
        Some("hold")
    );
    let (status, body) = request("sale-2").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.to_string().contains("paused"), "{body}");
    let (_, body) = call(&app, Method::GET, &base, Some(&owner), None).await;
    assert_eq!(body["data"]["hold"]["invoice_id"], invoice_id.to_string());
    assert_eq!(body["data"]["hold_after_days"], 14);
    let (_, body) = call(&app, Method::GET, "/v1/admin/billing", Some(&admin), None).await;
    assert_eq!(body["data"]["holds"][0]["organization_name"], "Shop");
    let placed: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_logs WHERE action = 'billing.hold_placed'")
            .fetch_one(&pool)
            .await
            .expect("audit");
    assert_eq!(placed, 1);

    // Paying the invoice is never blocked, and lifts the hold as soon as MTN confirms.
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("{base}/invoices/{invoice_id}/pay"))
        .header("authorization", format!("Bearer {owner}"))
        .header("idempotency-key", "bill-1")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "phone": "0772123456" }).to_string()))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    let body: Value = serde_json::from_slice(&bytes).expect("json");
    let payment = body["data"]["payment_id"]
        .as_str()
        .expect("payment")
        .to_owned();
    fake.outcomes.lock().expect("lock").insert(
        payment,
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-H1".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (_, body) = call(&app, Method::GET, &base, Some(&owner), None).await;
    assert!(body["data"]["hold"].is_null(), "{body}");
    let (status, body) = request("sale-3").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(
        overdue::reminder_email(&pool, invoice_id, overdue::ReminderKind::Overdue)
            .await
            .expect("email")
            .is_none(),
        "no reminders for paid invoices"
    );
    let lifted: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_logs WHERE action = 'billing.hold_lifted'")
            .fetch_one(&pool)
            .await
            .expect("audit");
    assert_eq!(lifted, 1);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn settlement_ledger_and_payout_numbers(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let app = app_with(pool.clone(), fake_providers(&fake));
    let providers = fake_providers(&fake);
    let (dev, dev_org, project) = developer(&app, "dev@example.com", "Acme").await;
    // Payouts on request and free daily payouts (not on the free plan).
    subscribe(&pool, &dev_org, "scale").await;
    let (shop, shop_org) = business(&app, "shop@example.com", "Shop").await;
    let (other, _, _) = developer(&app, "other@example.com", "Other").await;
    let key = sandbox_key(&app, &dev, &project).await;

    // A developer collection and a business (dashboard) collection, both confirmed.
    let (status, body) = pay(&app, &key, Some("s-1"), json!({ "amount_minor": 10000, "currency": "UGX", "phone": "0772123456", "description": "Order 1" })).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let api_payment = body["data"]["id"].as_str().expect("id").to_owned();
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/v1/organizations/{shop_org}/payments"))
        .header("authorization", format!("Bearer {shop}"))
        .header("idempotency-key", "shop-1")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "amount_minor": 5050, "currency": "UGX", "phone": "0772123456", "description": "Sugar" }).to_string()))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    assert_eq!(res.status(), StatusCode::CREATED);
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    let shop_payment = serde_json::from_slice::<Value>(&bytes).expect("json")["data"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    for (id, reference) in [(&api_payment, "FT-S1"), (&shop_payment, "FT-S2")] {
        fake.outcomes.lock().expect("lock").insert(
            id.clone(),
            kivanta_providers::ProviderOutcome::Successful {
                provider_reference: reference.into(),
            },
        );
    }
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("idempotent");

    // Held 48 hours (new payee); the plan's fee (scale 2.5%, starter 3%) rounded half up.
    let dev_settlement = format!("/v1/organizations/{dev_org}/settlement?project_id={project}");
    let (status, body) = call(&app, Method::GET, &dev_settlement, Some(&dev), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let sandbox = |b: &Value| {
        b["data"]["balances"]
            .as_array()
            .expect("balances")
            .iter()
            .find(|x| x["environment"] == "sandbox")
            .expect("sandbox")
            .clone()
    };
    let bal = sandbox(&body);
    assert_eq!(
        (
            bal["pending_minor"].as_i64(),
            bal["available_minor"].as_i64(),
            bal["fees_minor"].as_i64()
        ),
        (Some(9750), Some(0), Some(250))
    );
    assert_eq!(body["data"]["items"][0]["hold_hours"], 48);
    assert_eq!(body["data"]["items"][0]["description"], "Order 1");
    let shop_settlement = format!("/v1/organizations/{shop_org}/settlement");
    let (_, body) = call(&app, Method::GET, &shop_settlement, Some(&shop), None).await;
    let bal = sandbox(&body);
    assert_eq!(
        (bal["pending_minor"].as_i64(), bal["fees_minor"].as_i64()),
        (Some(4898), Some(152))
    );

    // Payees: developers per project, businesses as one; tenants are isolated.
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{dev_org}/settlement"),
        Some(&dev),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(&app, Method::GET, &dev_settlement, Some(&other), None).await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status}"
    );

    // Ledger: every transfer balances, entries can't be edited, and the totals add up.
    let unbalanced: i64 = sqlx::query_scalar("SELECT count(*) FROM (SELECT transfer_id FROM ledger_entries GROUP BY transfer_id HAVING SUM(amount_minor) <> 0) x")
        .fetch_one(&pool).await.expect("sum");
    assert_eq!(unbalanced, 0);
    assert!(
        sqlx::query("UPDATE ledger_entries SET amount_minor = 1")
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ledger_entries")
            .execute(&pool)
            .await
            .is_err()
    );
    let collected: i64 = sqlx::query_scalar(
        "SELECT -SUM(amount_minor)::bigint FROM ledger_entries WHERE account = 'mtn_collection'",
    )
    .fetch_one(&pool)
    .await
    .expect("sum");
    assert_eq!(collected, 15050);

    // After the hold, money becomes available exactly once.
    sqlx::query("UPDATE settlement_items SET available_at = now() - interval '1 minute'")
        .execute(&pool)
        .await
        .expect("age");
    assert_eq!(
        kivanta_payments::settlement::release_due(&pool)
            .await
            .expect("release"),
        2
    );
    assert_eq!(
        kivanta_payments::settlement::release_due(&pool)
            .await
            .expect("release"),
        0
    );
    let (_, body) = call(&app, Method::GET, &dev_settlement, Some(&dev), None).await;
    let bal = sandbox(&body);
    assert_eq!(
        (
            bal["pending_minor"].as_i64(),
            bal["available_minor"].as_i64()
        ),
        (Some(0), Some(9750))
    );

    // Payout numbers: MTN or Airtel, active accounts only, owners only.
    let account = format!("/v1/organizations/{dev_org}/payout-account?project_id={project}");
    let (status, body) = call(
        &app,
        Method::PUT,
        &account,
        Some(&dev),
        Some(json!({ "phone": "0702123456" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "Airtel isn't set up here: {body}"
    );
    for (phone, why) in [
        ("0712123456", "neither network"),
        ("0772123999", "inactive"),
        ("123", "invalid"),
    ] {
        let (status, body) = call(
            &app,
            Method::PUT,
            &account,
            Some(&dev),
            Some(json!({ "phone": phone })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{why}: {body}");
    }
    let (status, body) = call(
        &app,
        Method::PUT,
        &account,
        Some(&dev),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"]["active"]["number"], "256*******456",
        "first number applies at once"
    );
    assert_eq!(body["data"]["active"]["account_name"], "Jane Nakato");
    let (status, _) = call(
        &app,
        Method::PUT,
        &account,
        Some(&dev),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, body) = call(
        &app,
        Method::PUT,
        &account,
        Some(&dev),
        Some(json!({ "phone": "0782123457" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"]["active"]["number"], "256*******456",
        "a change waits"
    );
    assert_eq!(body["data"]["pending"]["number"], "256*******457");
    let (status, body) = call(
        &app,
        Method::DELETE,
        &format!("/v1/organizations/{dev_org}/payout-account/pending?project_id={project}"),
        Some(&dev),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["data"]["pending"].is_null());
    call(
        &app,
        Method::PUT,
        &account,
        Some(&dev),
        Some(json!({ "phone": "0782123457" })),
    )
    .await;
    assert_eq!(
        kivanta_payments::payout_accounts::activate_due(&pool)
            .await
            .expect("activate"),
        0,
        "not before 48 hours"
    );
    sqlx::query("UPDATE payout_accounts SET activates_at = now() - interval '1 minute' WHERE status = 'pending'").execute(&pool).await.expect("age");
    assert_eq!(
        kivanta_payments::payout_accounts::activate_due(&pool)
            .await
            .expect("activate"),
        1
    );
    let (_, body) = call(&app, Method::GET, &account, Some(&dev), None).await;
    assert_eq!(body["data"]["active"]["number"], "256*******457");
    let emails: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox_events WHERE topic = 'payouts.payout_account.changed'",
    )
    .fetch_one(&pool)
    .await
    .expect("events");
    assert_eq!(
        emails, 5,
        "every set, change, cancel and activation emails the owners"
    );
    let events: Vec<String> = sqlx::query_scalar(
        "SELECT payload->>'event' FROM outbox_events
          WHERE topic = 'payouts.payout_account.changed' ORDER BY created_at, id",
    )
    .fetch_all(&pool)
    .await
    .expect("events");
    assert_eq!(
        events,
        [
            "requested",
            "requested",
            "cancelled",
            "requested",
            "activated"
        ]
    );
    let by: Option<String> = sqlx::query_scalar(
        "SELECT payload->>'by_user_id' FROM outbox_events
          WHERE topic = 'payouts.payout_account.changed' AND payload->>'event' = 'cancelled'",
    )
    .fetch_one(&pool)
    .await
    .expect("by");
    assert!(by.is_some(), "the cancel email names who cancelled");
    let email = kivanta_payments::payout_accounts::change_email(
        &pool,
        sqlx::query_scalar("SELECT id FROM payout_accounts WHERE status = 'active'")
            .fetch_one(&pool)
            .await
            .expect("id"),
    )
    .await
    .expect("email")
    .expect("found");
    assert_eq!(email.recipients.len(), 1);
    let stored: String =
        sqlx::query_scalar("SELECT msisdn FROM payout_accounts WHERE status = 'active'")
            .fetch_one(&pool)
            .await
            .expect("msisdn");
    assert_eq!(stored, "256782123457");
    let (status, _) = call(
        &app,
        Method::PUT,
        &account,
        Some(&other),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status}"
    );
}

#[derive(Default)]
struct FakePayouts {
    transfers: std::sync::Mutex<Vec<kivanta_providers::TransferRequest>>,
    reject: std::sync::atomic::AtomicBool,
    outcomes:
        std::sync::Mutex<std::collections::HashMap<String, kivanta_providers::ProviderOutcome>>,
}

#[async_trait::async_trait]
impl kivanta_providers::PayoutProvider for FakePayouts {
    fn id(&self) -> kivanta_providers::ProviderId {
        kivanta_providers::ProviderId::MtnMomoUg
    }
    async fn transfer(
        &self,
        request: &kivanta_providers::TransferRequest,
    ) -> Result<kivanta_providers::TransferAccepted, kivanta_providers::ProviderError> {
        self.transfers.lock().expect("lock").push(request.clone());
        if self.reject.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(kivanta_providers::ProviderError::Rejected {
                code: "PAYEE_NOT_FOUND".into(),
                message: String::new(),
            });
        }
        Ok(kivanta_providers::TransferAccepted {
            provider_reference: request.reference.clone(),
        })
    }
    async fn transfer_status(
        &self,
        reference: &str,
    ) -> Result<kivanta_providers::ProviderOutcome, kivanta_providers::ProviderError> {
        Ok(self
            .outcomes
            .lock()
            .expect("lock")
            .get(reference)
            .cloned()
            .unwrap_or(kivanta_providers::ProviderOutcome::Pending))
    }
    async fn balance(
        &self,
    ) -> Result<kivanta_providers::AccountBalance, kivanta_providers::ProviderError> {
        Ok(kivanta_providers::AccountBalance {
            available: "0".into(),
            currency: "EUR".into(),
        })
    }
}

/// Puts `amount` in a payee's available balance, as a released collection would.
async fn seed_available(pool: &PgPool, org: &str, project: Option<&str>, amount: i64) {
    let org: uuid::Uuid = org.parse().expect("org");
    let project: Option<uuid::Uuid> = project.map(|p| p.parse().expect("project"));
    let mut tx = pool.begin().await.expect("tx");
    let transfer = uuid::Uuid::now_v7();
    for (account, owner, amount) in [
        ("mtn_collection", None, -amount),
        ("payee_available", Some(org), amount),
    ] {
        sqlx::query(
            "INSERT INTO ledger_entries (id, transfer_id, environment, account, organization_id, project_id, amount_minor, kind)
             VALUES ($1, $2, 'sandbox', $3, $4, $5, $6, 'release')",
        )
        .bind(uuid::Uuid::now_v7())
        .bind(transfer)
        .bind(account)
        .bind(owner)
        .bind(project.filter(|_| owner.is_some()))
        .bind(amount)
        .execute(&mut *tx)
        .await
        .expect("entry");
    }
    tx.commit().await.expect("commit");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn payouts_reserve_send_and_settle(pool: PgPool) {
    use kivanta_payments::payouts;
    use kivanta_projects::Environment;

    let fake = std::sync::Arc::new(FakeProvider::default());
    let app = app_with(pool.clone(), fake_providers(&fake));
    let mtn = std::sync::Arc::new(FakePayouts::default());
    let adapter = {
        let mtn = mtn.clone();
        move |e: Environment, _: kivanta_providers::ProviderId| {
            (e == Environment::Sandbox)
                .then(|| mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>)
        }
    };
    let (dev, dev_org, project) = developer(&app, "dev@example.com", "Acme").await;
    // Payouts on request and free daily payouts (not on the free plan).
    subscribe(&pool, &dev_org, "scale").await;
    let (other, _, _) = developer(&app, "other@example.com", "Other").await;
    let control = staff(&app, &pool, "staff@kivanta.test", "platform_super_admin").await;
    let payouts_url = format!("/v1/organizations/{dev_org}/payouts?project_id={project}");
    let settlement_url = format!("/v1/organizations/{dev_org}/settlement?project_id={project}");
    let ask = |amount: Option<i64>| {
        let mut body = json!({ "environment": "sandbox" });
        if let Some(a) = amount {
            body["amount_minor"] = json!(a);
        }
        body
    };
    let balance = |app: Router, dev: String, url: String| async move {
        let (_, body) = call(&app, Method::GET, &url, Some(&dev), None).await;
        let b = body["data"]["balances"]
            .as_array()
            .expect("balances")
            .iter()
            .find(|x| x["environment"] == "sandbox")
            .expect("sandbox")
            .clone();
        (
            b["available_minor"].as_i64().expect("a"),
            b["in_payout_minor"].as_i64().expect("i"),
            b["paid_out_minor"].as_i64().expect("p"),
        )
    };
    let due_now = || async {
        sqlx::query("UPDATE payouts SET next_attempt_at = now()")
            .execute(&pool)
            .await
            .expect("due");
    };

    // No payout number yet.
    seed_available(&pool, &dev_org, Some(&project), 50_000).await;
    let (status, body) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(ask(None)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("/v1/organizations/{dev_org}/payout-account?project_id={project}"),
        Some(&dev),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Below the minimum, above the balance, and someone else's payee.
    for amount in [9_999, 50_001] {
        let (status, body) = call(
            &app,
            Method::POST,
            &payouts_url,
            Some(&dev),
            Some(ask(Some(amount))),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{amount}: {body}");
    }
    let (status, _) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&other),
        Some(ask(None)),
    )
    .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status}"
    );

    // The whole balance is reserved at once; a second request waits.
    let (status, body) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(ask(None)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let payout_id = body["data"]["id"].as_str().expect("id").to_owned();
    assert_eq!(body["data"]["amount_minor"], 50_000);
    assert_eq!(
        body["data"]["mtn_fee_minor"], 0,
        "the sandbox charges no fee"
    );
    assert_eq!(body["data"]["status"], "queued");
    assert_eq!(body["data"]["number"], "256*******456");
    let (status, _) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(ask(None)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        balance(app.clone(), dev.clone(), settlement_url.clone()).await,
        (0, 50_000, 0)
    );

    // Sent once, with the payout id as MTN's reference; paid when MTN confirms.
    let s = payouts::process(&pool, &adapter).await.expect("process");
    assert_eq!(s.sent, 1);
    {
        let sent = mtn.transfers.lock().expect("lock");
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].reference, payout_id);
        assert_eq!(sent[0].amount.amount_minor, 50_000);
        assert_eq!(sent[0].payee.as_str(), "256772123456");
    }
    assert_eq!(
        payouts::process(&pool, &adapter).await.expect("process"),
        payouts::ProcessSummary::default(),
        "nothing to do before the next check"
    );
    due_now().await;
    payouts::process(&pool, &adapter)
        .await
        .expect("still pending");
    mtn.outcomes.lock().expect("lock").insert(
        payout_id.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "MTN-777".into(),
        },
    );
    due_now().await;
    let s = payouts::process(&pool, &adapter).await.expect("process");
    assert_eq!(s.succeeded, 1);
    assert_eq!(
        mtn.transfers.lock().expect("lock").len(),
        1,
        "never sent twice"
    );
    assert_eq!(
        balance(app.clone(), dev.clone(), settlement_url.clone()).await,
        (0, 0, 50_000)
    );
    let (_, body) = call(&app, Method::GET, &payouts_url, Some(&dev), None).await;
    assert_eq!(body["data"]["payouts"][0]["status"], "succeeded");
    assert_eq!(body["data"]["payouts"][0]["provider_reference"], "MTN-777");
    let email = payouts::finished_email(&pool, payout_id.parse().expect("uuid"))
        .await
        .expect("email")
        .expect("found");
    assert_eq!(email.recipients.len(), 1);

    // MTN refuses: the money goes back to the available balance.
    seed_available(&pool, &dev_org, Some(&project), 20_000).await;
    mtn.reject.store(true, std::sync::atomic::Ordering::SeqCst);
    let (status, _) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(ask(None)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let s = payouts::process(&pool, &adapter).await.expect("process");
    assert_eq!(s.failed, 1);
    assert_eq!(
        balance(app.clone(), dev.clone(), settlement_url.clone()).await,
        (20_000, 0, 50_000)
    );
    mtn.reject.store(false, std::sync::atomic::Ordering::SeqCst);

    // MTN never hears of it: re-sent with the same reference, then staff review.
    let (_, body) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(ask(Some(10_000))),
    )
    .await;
    let lost = body["data"]["id"].as_str().expect("id").to_owned();
    mtn.outcomes
        .lock()
        .expect("lock")
        .insert(lost.clone(), kivanta_providers::ProviderOutcome::Unknown);
    for _ in 0..payouts::MAX_ATTEMPTS + 1 {
        due_now().await;
        payouts::process(&pool, &adapter).await.expect("process");
    }
    let (_, body) = call(&app, Method::GET, &payouts_url, Some(&dev), None).await;
    assert_eq!(body["data"]["payouts"][0]["status"], "review");
    let sends = mtn
        .transfers
        .lock()
        .expect("lock")
        .iter()
        .filter(|t| t.reference == lost)
        .count();
    assert_eq!(sends, payouts::MAX_ATTEMPTS as usize);
    assert_eq!(
        balance(app.clone(), dev.clone(), settlement_url.clone()).await,
        (10_000, 10_000, 50_000),
        "money under review stays reserved"
    );
    sqlx::query("UPDATE payouts SET status = 'failed' WHERE status = 'review'")
        .execute(&pool)
        .await
        .expect("clear");

    // Staff pauses and open risk flags stop new payouts.
    let pause = format!("/v1/admin/organizations/{dev_org}/payouts/pause");
    let (status, _) = call(
        &app,
        Method::POST,
        &pause,
        Some(&dev),
        Some(json!({ "reason": "x" })),
    )
    .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status}"
    );
    let (status, body) = call(
        &app,
        Method::POST,
        &pause,
        Some(&control),
        Some(json!({ "reason": "Checking documents" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, body) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(ask(None)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body.to_string().contains("Checking documents"), "{body}");
    let (_, body) = call(&app, Method::GET, &payouts_url, Some(&dev), None).await;
    assert!(body["data"]["paused_sandbox"].as_str().is_some());
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/organizations/{dev_org}/payouts/resume"),
        Some(&control),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    sqlx::query(
        "INSERT INTO risk_flags (id, rule, dedupe_key, organization_id, environment, summary)
         VALUES (gen_random_uuid(), 'large_payment', 'test', $1, 'sandbox', 'Large payment')",
    )
    .bind(dev_org.parse::<uuid::Uuid>().expect("org"))
    .execute(&pool)
    .await
    .expect("flag");
    let (status, _) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(ask(None)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    sqlx::query("UPDATE risk_flags SET status = 'dismissed', reviewed_at = now()")
        .execute(&pool)
        .await
        .expect("dismiss");

    // The daily schedule queues one payout per payee per day, after the hour.
    let hour = kivanta_payments::settlement::rules().scheduled_payout_hour_eat;
    // Today in Kampala (UTC+3), which is already tomorrow after 21:00 UTC.
    let today = (chrono::Utc::now() + chrono::Duration::hours(3)).date_naive();
    let at =
        |h: i64| today.and_hms_opt(0, 0, 0).expect("t").and_utc() + chrono::Duration::hours(h - 3);
    assert_eq!(
        payouts::schedule_due(&pool, at(hour) - chrono::Duration::minutes(1))
            .await
            .expect("s"),
        0
    );
    sqlx::query("UPDATE payouts SET created_at = now() - interval '2 days'")
        .execute(&pool)
        .await
        .expect("age");
    assert_eq!(
        payouts::schedule_due(&pool, chrono::Utc::now().max(at(hour)))
            .await
            .expect("s"),
        1
    );
    assert_eq!(
        payouts::schedule_due(&pool, chrono::Utc::now().max(at(hour)))
            .await
            .expect("s"),
        0
    );

    // Ledger still balances.
    let unbalanced: i64 = sqlx::query_scalar("SELECT count(*) FROM (SELECT transfer_id FROM ledger_entries GROUP BY transfer_id HAVING SUM(amount_minor) <> 0) x")
        .fetch_one(&pool).await.expect("sum");
    assert_eq!(unbalanced, 0);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn reconciliation_checks_ledger_and_mtn_and_pauses_payouts(pool: PgPool) {
    use kivanta_payments::{payouts, reconciliation};
    use kivanta_projects::Environment;

    let fake = std::sync::Arc::new(FakeProvider::default());
    let app = app_with(pool.clone(), fake_providers(&fake));
    let mtn = std::sync::Arc::new(FakePayouts::default());
    let adapters = || reconciliation::Networks {
        collection: Some(fake.clone() as std::sync::Arc<dyn kivanta_providers::MobileMoneyProvider>),
        payouts: Some(mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>),
        ..Default::default()
    };
    let send = {
        let mtn = mtn.clone();
        move |e: Environment, _: kivanta_providers::ProviderId| {
            (e == Environment::Sandbox)
                .then(|| mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>)
        }
    };
    let (dev, dev_org, project) = developer(&app, "dev@example.com", "Acme").await;
    // Payouts on request and free daily payouts (not on the free plan).
    subscribe(&pool, &dev_org, "scale").await;
    let control = staff(&app, &pool, "staff@kivanta.test", "platform_super_admin").await;
    let payouts_url = format!("/v1/organizations/{dev_org}/payouts?project_id={project}");
    call(
        &app,
        Method::PUT,
        &format!("/v1/organizations/{dev_org}/payout-account?project_id={project}"),
        Some(&dev),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;

    // A completed payout today, confirmed by MTN.
    seed_available(&pool, &dev_org, Some(&project), 30_000).await;
    let (status, body) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(json!({ "environment": "sandbox", "amount_minor": 20_000 })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let payout_id = body["data"]["id"].as_str().expect("id").to_owned();
    payouts::process(&pool, &send).await.expect("send");
    mtn.outcomes.lock().expect("lock").insert(
        payout_id.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "MTN-1".into(),
        },
    );
    sqlx::query("UPDATE payouts SET next_attempt_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    assert_eq!(
        payouts::process(&pool, &send)
            .await
            .expect("confirm")
            .succeeded,
        1
    );

    // Tomorrow's run checks today: everything matches.
    let tomorrow = chrono::Utc::now() + chrono::Duration::days(1);
    let run = reconciliation::run(&pool, Environment::Sandbox, tomorrow, &adapters(), None)
        .await
        .expect("run");
    assert_eq!(
        run.status,
        reconciliation::RunStatus::Matched,
        "{:?}",
        run.checks
    );
    let payouts_check = run
        .checks
        .iter()
        .find(|c| c.key == "payouts_confirmed")
        .expect("check");
    assert_eq!(payouts_check.detail, "1 confirmed by MTN");
    assert_eq!(
        run.checks
            .iter()
            .find(|c| c.key == "funds_cover")
            .expect("funds")
            .outcome,
        reconciliation::CheckOutcome::Skipped
    );

    // MTN now says the payout failed: mismatch, and every sandbox payout stops.
    mtn.outcomes.lock().expect("lock").insert(
        payout_id.clone(),
        kivanta_providers::ProviderOutcome::Failed {
            reason: "REVERSED".into(),
        },
    );
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/admin/reconciliation/sandbox/run",
        Some(&dev),
        None,
    )
    .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status}: {body}"
    );
    let run = reconciliation::run(&pool, Environment::Sandbox, tomorrow, &adapters(), None)
        .await
        .expect("run");
    assert_eq!(run.status, reconciliation::RunStatus::Mismatch);
    // Staff are alerted once per pause, not again on a rerun while paused.
    reconciliation::run(&pool, Environment::Sandbox, tomorrow, &adapters(), None)
        .await
        .expect("rerun");
    let alerts: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE topic = 'control.alert.raised'",
    )
    .fetch_all(&pool)
    .await
    .expect("alerts");
    assert_eq!(alerts.len(), 1, "{alerts:?}");
    assert_eq!(alerts[0]["kind"], "reconciliation_mismatch");
    assert_eq!(alerts[0]["environment"], "sandbox");
    assert_eq!(alerts[0]["path"], "/admin/reconciliation");
    let (status, body) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(json!({ "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.to_string().contains("checks its records"), "{body}");
    let (status, body) = call(
        &app,
        Method::GET,
        "/v1/admin/reconciliation",
        Some(&control),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["pauses"][0]["environment"], "sandbox");
    assert_eq!(
        body["data"]["runs"].as_array().expect("runs").len(),
        1,
        "a rerun replaces the day"
    );
    let resume = "/v1/admin/reconciliation/sandbox/resume";
    let (status, _) = call(&app, Method::POST, resume, Some(&control), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, Method::POST, resume, Some(&control), None).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // A ledger movement with no payout behind it is caught.
    mtn.outcomes.lock().expect("lock").insert(
        payout_id.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "MTN-1".into(),
        },
    );
    let transfer = uuid::Uuid::now_v7();
    let org: uuid::Uuid = dev_org.parse().expect("org");
    let proj: uuid::Uuid = project.parse().expect("project");
    let mut tx = pool.begin().await.expect("tx");
    for (account, amount) in [("payee_available", -5_000_i64), ("payee_paid_out", 5_000)] {
        sqlx::query("INSERT INTO ledger_entries (id, transfer_id, environment, account, organization_id, project_id, amount_minor, kind) VALUES ($1, $2, 'sandbox', $3, $4, $5, $6, 'payout_paid')")
            .bind(uuid::Uuid::now_v7()).bind(transfer).bind(account).bind(org).bind(proj).bind(amount)
            .execute(&mut *tx).await.expect("entry");
    }
    tx.commit().await.expect("commit");
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/admin/reconciliation/sandbox/run",
        Some(&control),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "mismatch", "{body}");
    let failed: Vec<&str> = body["data"]["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .filter(|c| c["outcome"] == "failed")
        .map(|c| c["key"].as_str().expect("key"))
        .collect();
    assert_eq!(failed, vec!["paid_out_matches"]);

    // The worker runs once per day per environment, after 02:00 EAT.
    sqlx::query("DELETE FROM payout_environment_pauses")
        .execute(&pool)
        .await
        .expect("clear");
    sqlx::query("DELETE FROM reconciliation_runs")
        .execute(&pool)
        .await
        .expect("clear");
    let day = (chrono::Utc::now() + chrono::Duration::hours(3)).date_naive();
    let at =
        |h: i64| day.and_hms_opt(0, 0, 0).expect("t").and_utc() + chrono::Duration::hours(h - 3);
    let only_sandbox = |e: Environment| match e {
        Environment::Sandbox => adapters(),
        Environment::Live => reconciliation::Networks::default(),
    };
    assert!(
        reconciliation::run_due(&pool, at(1), only_sandbox)
            .await
            .expect("early")
            .is_empty()
    );
    assert_eq!(
        reconciliation::run_due(&pool, at(3), only_sandbox)
            .await
            .expect("run")
            .len(),
        1
    );
    assert!(
        reconciliation::run_due(&pool, at(4), only_sandbox)
            .await
            .expect("again")
            .is_empty()
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_settles_payouts_under_review(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let app = app_with(pool.clone(), fake_providers(&fake));
    let (dev, dev_org, project) = developer(&app, "dev@example.com", "Acme").await;
    // Payouts on request and free daily payouts (not on the free plan).
    subscribe(&pool, &dev_org, "scale").await;
    let control = staff(&app, &pool, "staff@kivanta.test", "platform_super_admin").await;
    call(
        &app,
        Method::PUT,
        &format!("/v1/organizations/{dev_org}/payout-account?project_id={project}"),
        Some(&dev),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;
    seed_available(&pool, &dev_org, Some(&project), 40_000).await;
    let payouts_url = format!("/v1/organizations/{dev_org}/payouts?project_id={project}");
    let review_one = || async {
        let (status, body) = call(
            &app,
            Method::POST,
            &payouts_url,
            Some(&dev),
            Some(json!({ "environment": "sandbox", "amount_minor": 15_000 })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let id = body["data"]["id"].as_str().expect("id").to_owned();
        // As if MTN never heard of it after every retry.
        sqlx::query("UPDATE payouts SET status = 'review' WHERE id = $1::uuid")
            .bind(&id)
            .execute(&pool)
            .await
            .expect("review");
        id
    };
    let first = review_one().await;

    let (status, body) = call(&app, Method::GET, "/v1/admin/payouts", Some(&dev), None).await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status}: {body}"
    );
    let (status, body) = call(&app, Method::GET, "/v1/admin/payouts", Some(&control), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["review"].as_array().expect("review").len(), 1);
    let sandbox = body["data"]["balances"]
        .as_array()
        .expect("b")
        .iter()
        .find(|b| b["environment"] == "sandbox")
        .expect("sandbox")
        .clone();
    assert_eq!(
        (
            sandbox["available_minor"].as_i64(),
            sandbox["in_payout_minor"].as_i64()
        ),
        (Some(25_000), Some(15_000))
    );

    // Paid needs MTN's transaction id and a note.
    let resolve = |id: &str| format!("/v1/admin/payouts/{id}/resolve");
    let (status, _) = call(
        &app,
        Method::POST,
        &resolve(&first),
        Some(&control),
        Some(json!({ "decision": "paid", "note": "Found in MTN statement" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(
        &app,
        Method::POST,
        &resolve(&first),
        Some(&control),
        Some(json!({ "decision": "paid", "provider_reference": "MTN-55", "note": " " })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(&app, Method::POST, &resolve(&first), Some(&control), Some(json!({ "decision": "paid", "provider_reference": "MTN-55", "note": "Found in MTN statement" }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, _) = call(
        &app,
        Method::POST,
        &resolve(&first),
        Some(&control),
        Some(json!({ "decision": "failed", "note": "again" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "settled once only");
    let second = review_one().await;
    let (status, body) = call(
        &app,
        Method::POST,
        &resolve(&second),
        Some(&control),
        Some(json!({ "decision": "failed", "note": "Not in MTN statement" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    let (_, body) = call(&app, Method::GET, "/v1/admin/payouts", Some(&control), None).await;
    assert!(
        body["data"]["review"]
            .as_array()
            .expect("review")
            .is_empty()
    );
    let sandbox = body["data"]["balances"]
        .as_array()
        .expect("b")
        .iter()
        .find(|b| b["environment"] == "sandbox")
        .expect("sandbox")
        .clone();
    assert_eq!(
        (
            sandbox["available_minor"].as_i64(),
            sandbox["in_payout_minor"].as_i64(),
            sandbox["paid_out_minor"].as_i64()
        ),
        (Some(25_000), Some(0), Some(15_000))
    );
    let audited: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_logs WHERE target_type = 'payout' AND actor_type = 'user' AND action IN ('payout.succeeded', 'payout.failed')")
        .fetch_one(&pool).await.expect("audit");
    assert_eq!(audited, 2, "staff decisions are audited under their name");
    let finished: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox_events WHERE topic = 'payouts.payout.finished'",
    )
    .fetch_one(&pool)
    .await
    .expect("emails");
    assert_eq!(finished, 2, "owners are told either way");

    // A staff pause shows in the overview.
    call(
        &app,
        Method::POST,
        &format!("/v1/admin/organizations/{dev_org}/payouts/pause"),
        Some(&control),
        Some(json!({ "reason": "Checking documents" })),
    )
    .await;
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/admin/payouts?organization_id={dev_org}"),
        Some(&control),
        None,
    )
    .await;
    assert_eq!(body["data"]["paused"][0]["reason"], "Checking documents");
    assert_eq!(body["data"]["payouts"].as_array().expect("p").len(), 2);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn message_templates_fill_placeholders(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let (other, other_org) = business(&app, "other@example.com", "Other").await;
    let base = format!("/v1/organizations/{org}");
    sqlx::query(
        "INSERT INTO credit_accounts (organization_id, environment, kind, balance)
         VALUES ($1, 'sandbox', 'sms', 10)",
    )
    .bind(uuid::Uuid::parse_str(&org).expect("org"))
    .execute(&pool)
    .await
    .expect("credits");
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{base}/message-templates"),
        Some(&owner),
        Some(json!({ "name": "Mine", "channel": "sms", "body": "Hi" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "no plan with custom templates: {body}"
    );
    assert_eq!(body["error"]["code"], "plan_limit_reached");
    assert_eq!(
        body["error"]["plan_limit"]["limit"],
        "custom_message_templates"
    );
    assert_eq!(body["error"]["plan_limit"]["upgrade_to"], "Growth");
    subscribe(&pool, &org, "growth").await;

    // Bad text and wrong subject use are refused.
    for bad in [
        json!({ "name": "x", "channel": "sms", "body": "Hi {{Name}}" }),
        json!({ "name": "x", "channel": "sms", "body": "Hi {{name" }),
        json!({ "name": "x", "channel": "sms", "subject": "S", "body": "Hi" }),
        json!({ "name": "x", "channel": "email", "body": "Hi" }),
    ] {
        let (status, body) = call(
            &app,
            Method::POST,
            &format!("{base}/message-templates"),
            Some(&owner),
            Some(bad),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let reminder = json!({ "name": "Reminder", "channel": "sms",
        "body": "Hi {{customer_name}}, UGX {{amount}} is due." });
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{base}/message-templates"),
        Some(&owner),
        Some(reminder.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        body["data"]["placeholders"],
        json!(["customer_name", "amount"])
    );
    let template = body["data"]["id"].as_str().expect("id").to_owned();
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{base}/message-templates"),
        Some(&owner),
        Some(reminder),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "names are unique");
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{other_org}/message-templates/{template}"),
        Some(&other),
        None,
    )
    .await;
    assert_ne!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("{base}/message-templates"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "other tenants cannot see them"
    );

    // Sending needs every value; the stored message has the filled text.
    let send = |vars: Value| json!({ "channel": "sms", "to": "0772123456", "template_id": template, "variables": vars });
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{base}/messages"),
        Some(&owner),
        Some(send(json!({ "customer_name": "Jane" }))),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{base}/messages"),
        Some(&owner),
        Some(send(json!({ "customer_name": "Jane", "amount": "5,000" }))),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let message = body["data"]["id"].as_str().expect("id").to_owned();
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/messages/{message}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["body"], "Hi Jane, UGX 5,000 is due.", "{body}");
    let (status, body) = call(&app, Method::POST, &format!("{base}/messages"), Some(&owner),
        Some(json!({ "channel": "email", "to": "a@example.com", "template_id": template, "variables": {} }))).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "channel must match: {body}"
    );

    // Edit and delete; a deleted template can no longer be used.
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/message-templates/{template}"),
        Some(&owner),
        Some(json!({ "name": "Reminder", "channel": "sms", "body": "Pay {{amount}}" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["placeholders"], json!(["amount"]));
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("{base}/message-templates/{template}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/message-templates"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["templates"], json!([]));
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("{base}/messages"),
        Some(&owner),
        Some(send(json!({ "amount": "1" }))),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn invoice_reminders_go_once_and_on_request(pool: PgPool) {
    use chrono::{Duration as Days, TimeZone, Utc};
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let (other, _) = business(&app, "other@example.com", "Other").await;
    let org_id = uuid::Uuid::parse_str(&org).expect("org");
    let base = format!("/v1/organizations/{org}");
    // 10:00 in Kampala today, and 08:00 (too early).
    let today = (Utc::now() + Days::hours(3)).date_naive();
    let at = |h: u32| Utc.from_utc_datetime(&today.and_hms_opt(h - 3, 0, 0).expect("time"));
    let invoice = |name: &str, phone: Option<&str>| {
        json!({ "customer_name": name, "customer_phone": phone,
                "items": [{ "description": "Cement", "quantity": 2, "unit_amount_minor": 10000 }],
                "due_date": (today + Days::days(3)).to_string() })
    };
    let mut ids = Vec::new();
    for (name, phone) in [
        ("Soon", Some("0772123456")),
        ("Late", Some("0772123457")),
        ("Nobody", None),
    ] {
        let (status, body) = call(
            &app,
            Method::POST,
            &format!("{base}/invoices"),
            Some(&owner),
            Some(invoice(name, phone)),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        ids.push(body["data"]["id"].as_str().expect("id").to_owned());
    }
    sqlx::query("UPDATE invoices SET due_date = $1 WHERE id = $2::uuid")
        .bind(today - Days::days(3))
        .bind(&ids[1])
        .execute(&pool)
        .await
        .expect("overdue");

    // Off by default: nothing is sent.
    let url = "https://app.example";
    assert_eq!(
        kivanta_payments::invoice_reminders::run_due(&pool, at(10), url)
            .await
            .expect("run"),
        0
    );
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/notification-settings"),
        Some(&owner),
        Some(json!({ "sms_receipts": false, "invoice_reminders": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        kivanta_payments::invoice_reminders::run_due(&pool, at(8), url)
            .await
            .expect("run"),
        0,
        "not before 09:00"
    );
    // Automatic reminders are not part of the free plan; growth has them.
    assert_eq!(
        kivanta_payments::invoice_reminders::run_due(&pool, at(10), url)
            .await
            .expect("run"),
        0,
        "starter: no automatic reminders"
    );
    let claimed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM invoice_reminders")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(claimed, 0, "skipped, not recorded");
    subscribe(&pool, &org, "growth").await;

    // One credit only: the first reminder goes, the next is recorded as skipped.
    sqlx::query("INSERT INTO credit_accounts (organization_id, environment, kind, balance) VALUES ($1, 'sandbox', 'sms', 1)")
        .bind(org_id)
        .execute(&pool)
        .await
        .expect("credits");
    assert_eq!(
        kivanta_payments::invoice_reminders::run_due(&pool, at(10), url)
            .await
            .expect("run"),
        1
    );
    assert_eq!(
        kivanta_payments::invoice_reminders::run_due(&pool, at(11), url)
            .await
            .expect("run"),
        0,
        "once each"
    );
    let reminders = |id: &str| format!("{base}/invoices/{id}/reminders");
    let (_, soon) = call(&app, Method::GET, &reminders(&ids[0]), Some(&owner), None).await;
    let (_, late) = call(&app, Method::GET, &reminders(&ids[1]), Some(&owner), None).await;
    let sent: Vec<&Value> = [&soon, &late]
        .iter()
        .flat_map(|b| b["data"].as_array().expect("list"))
        .collect();
    assert_eq!(sent.len(), 2, "{soon} {late}");
    assert_eq!(
        sent.iter().filter(|r| r["message_id"].is_string()).count(),
        1
    );
    assert_eq!(
        sent.iter()
            .filter(|r| r["skipped_reason"].is_string())
            .count(),
        1
    );
    let body: String = sqlx::query_scalar("SELECT body FROM messages WHERE source = 'reminder'")
        .fetch_one(&pool)
        .await
        .expect("message");
    assert!(
        body.contains("UGX 20,000") && body.contains("https://app.example/pay/"),
        "{body}"
    );

    // On request: needs a contact and credits, then at most one an hour.
    let (status, _) = call(&app, Method::POST, &reminders(&ids[2]), Some(&owner), None).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "no phone or email"
    );
    let (status, _) = call(&app, Method::POST, &reminders(&ids[0]), Some(&owner), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "no credits left");
    sqlx::query("UPDATE credit_accounts SET balance = 5 WHERE organization_id = $1")
        .bind(org_id)
        .execute(&pool)
        .await
        .expect("credits");
    let (status, body) = call(&app, Method::POST, &reminders(&ids[1]), Some(&owner), None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["kind"], "manual");
    let (status, _) = call(&app, Method::POST, &reminders(&ids[1]), Some(&owner), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "one an hour");
    let (status, _) = call(&app, Method::POST, &reminders(&ids[0]), Some(&other), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_edits_message_templates(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@example.com", "platform_support").await;
    subscribe(&pool, &org, "scale").await;
    let (_, body) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{org}/message-templates"),
        Some(&owner),
        Some(json!({ "name": "Promo", "channel": "sms", "body": "Win big {{name}}" })),
    )
    .await;
    let id = body["data"]["id"].as_str().expect("id").to_owned();

    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/admin/message-templates",
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "not for customers");
    let (status, body) = call(
        &app,
        Method::GET,
        "/v1/admin/message-templates?q=shop",
        Some(&support),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["organization_name"], "Shop");
    assert_eq!(body["data"][0]["placeholders"], json!(["name"]));

    let edit = json!({ "name": "Promo", "channel": "sms", "body": "Hello {{name}}" });
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/v1/admin/message-templates/{id}"),
        Some(&support),
        Some(edit.clone()),
    )
    .await;
    assert_ne!(status, StatusCode::OK, "support can only look");
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("/v1/admin/message-templates/{id}"),
        Some(&admin),
        Some(edit),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/message-templates"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["templates"][0]["body"], "Hello {{name}}");
    let audited: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_logs WHERE action = 'message_template.updated' AND organization_id = $1::uuid")
        .bind(&org)
        .fetch_one(&pool)
        .await
        .expect("audit");
    assert_eq!(audited, 1);
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("/v1/admin/message-templates/{id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = call(
        &app,
        Method::GET,
        "/v1/admin/message-templates",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(body["data"], json!([]));
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn project_credits_are_set_aside_and_refunded_to_their_pool(pool: PgPool) {
    let app = app_with(pool.clone(), kivanta_payments::engine::Providers::default());
    let (token, org, project) = developer(&app, "dev@example.com", "Acme").await;
    let (other, _) = business(&app, "shop@example.com", "Shop").await;
    let key = sandbox_key(&app, &token, &project).await;
    let send_sms = || {
        let app = app.clone();
        let key = key.clone();
        async move {
            let req = Request::builder()
                .method(Method::POST)
                .uri("/v1/messages")
                .header("authorization", format!("Bearer {key}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "channel": "sms", "to": "+256772123456", "body": "Code 1234" })
                        .to_string(),
                ))
                .expect("request");
            app.oneshot(req).await.expect("response").status()
        }
    };
    sqlx::query("INSERT INTO credit_accounts (organization_id, environment, kind, balance) VALUES ($1::uuid, 'sandbox', 'sms', 10)")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("credits");
    let base = format!("/v1/organizations/{org}");
    let moves = format!("{base}/projects/{project}/credits");
    let org_sms = || async {
        let (_, body) = call(
            &app,
            Method::GET,
            &format!("{base}/credits"),
            Some(&token),
            None,
        )
        .await;
        body["data"]["balances"]["sms"].as_i64().expect("sms")
    };
    let project_sms = || async {
        let (_, body) = call(
            &app,
            Method::GET,
            &format!("{base}/project-credits"),
            Some(&token),
            None,
        )
        .await;
        body["data"][0]["sms"].clone()
    };
    assert_eq!(
        project_sms().await,
        Value::Null,
        "shares the organisation's credits"
    );

    let (status, _) = call(
        &app,
        Method::POST,
        &moves,
        Some(&token),
        Some(json!({ "action": "allocate", "kind": "sms", "credits": 11 })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "only 10 to give");
    let (status, body) = call(
        &app,
        Method::POST,
        &moves,
        Some(&token),
        Some(json!({ "action": "allocate", "kind": "sms", "credits": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!((org_sms().await, project_sms().await), (8, json!(2)));
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{org}/projects/{project}/credits"),
        Some(&other),
        Some(json!({ "action": "allocate", "kind": "sms", "credits": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "other tenants can't");

    // API messages now come out of the project's credits only.
    assert_eq!(send_sms().await, StatusCode::CREATED);
    assert_eq!(send_sms().await, StatusCode::CREATED);
    assert_eq!(
        send_sms().await,
        StatusCode::CONFLICT,
        "project pool empty; org credits untouched"
    );
    assert_eq!((org_sms().await, project_sms().await), (8, json!(0)));

    // A failed message refunds the project's pool.
    let row = kivanta_notifications::messages::claim_due(&pool, 1)
        .await
        .expect("claim")
        .remove(0);
    kivanta_notifications::messages::mark_failed(&pool, &row, "rejected")
        .await
        .expect("fail");
    assert_eq!(project_sms().await, json!(1));

    // Return and close: back to sharing.
    let (status, _) = call(
        &app,
        Method::POST,
        &moves,
        Some(&token),
        Some(json!({ "action": "return", "kind": "sms", "credits": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "only 1 left");
    let (status, body) = call(
        &app,
        Method::DELETE,
        &format!("{moves}/sms"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!((org_sms().await, project_sms().await), (9, Value::Null));
    assert_eq!(
        send_sms().await,
        StatusCode::CREATED,
        "uses the organisation's credits again"
    );
    assert_eq!(org_sms().await, 8);
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/credits/transactions"),
        Some(&token),
        None,
    )
    .await;
    let reasons: Vec<&str> = body["data"]
        .as_array()
        .expect("list")
        .iter()
        .filter_map(|t| t["reason"].as_str())
        .collect();
    assert!(
        reasons.contains(&"allocate") && reasons.contains(&"return"),
        "{reasons:?}"
    );
}

/// Puts the organisation on a plan (as its first member).
async fn subscribe(pool: &PgPool, org: &str, plan: &str) {
    sqlx::query(
        "INSERT INTO subscriptions (organization_id, plan_code, updated_by)
         SELECT $1::uuid, $2, user_id FROM organization_members WHERE organization_id = $1::uuid LIMIT 1
         ON CONFLICT (organization_id) DO UPDATE SET plan_code = $2, status = 'active'",
    )
    .bind(org)
    .bind(plan)
    .execute(pool)
    .await
    .expect("subscription");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn kivanta_default_templates_and_previews(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let base = format!("/v1/organizations/{org}");

    // Staff add a default; the business (no plan) can use it but not change it.
    let default = json!({ "name": "Payment due", "channel": "sms",
        "body": "Hello {{customer_name}}, {{business}} is waiting for UGX {{amount}}. {{pay_link}}" });
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/admin/message-templates",
        Some(&owner),
        Some(default.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "staff only");
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/admin/message-templates",
        Some(&admin),
        Some(default),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["kivanta_default"], true);
    let id = body["data"]["id"].as_str().expect("id").to_owned();

    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{base}/message-templates"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["custom_templates"], false, "{body}");
    assert_eq!(
        body["data"]["plans_with_custom_templates"],
        json!(["Growth", "Scale"])
    );
    assert_eq!(body["data"]["templates"][0]["id"], json!(id));
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/message-templates/{id}"),
        Some(&owner),
        Some(json!({ "name": "Mine", "channel": "sms", "body": "x" })),
    )
    .await;
    assert_ne!(
        status,
        StatusCode::OK,
        "defaults are read only for businesses"
    );
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("{base}/message-templates/{id}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Previews: example values fill the gaps; given values win.
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{base}/message-previews"),
        Some(&owner),
        Some(json!({ "template_id": id, "variables": { "customer_name": "Jane" } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"]["body"],
        "Hello Jane, Shop is waiting for UGX 25,000. http://localhost:3000/pay/example"
    );
    assert_eq!(body["data"]["credits"], 1);
    let (_, body) = call(
        &app,
        Method::POST,
        &format!("{base}/message-previews"),
        Some(&owner),
        Some(json!({ "channel": "sms", "body": format!("{{{{x}}}} {}", "a".repeat(200)) })),
    )
    .await;
    assert!(
        body["data"]["body"]
            .as_str()
            .expect("body")
            .starts_with("[x] "),
        "{body}"
    );
    assert_eq!(body["data"]["credits"], 2);
    let (_, body) = call(
        &app,
        Method::POST,
        &format!("{base}/message-previews"),
        Some(&owner),
        Some(json!({ "automatic": "payment_receipt" })),
    )
    .await;
    assert!(
        body["data"]["body"]
            .as_str()
            .expect("body")
            .starts_with("Shop: payment of UGX 25,000"),
        "{body}"
    );
    let (_, body) = call(
        &app,
        Method::POST,
        &format!("{base}/message-previews"),
        Some(&owner),
        Some(json!({ "automatic": "invoice_reminder", "channel": "email" })),
    )
    .await;
    assert_eq!(
        body["data"]["subject"], "Invoice INV-0042 from Shop",
        "{body}"
    );
    // The business can pick the default for reminders; the preview then uses it.
    let (status, _) = call(&app, Method::PUT, &format!("{base}/notification-settings"), Some(&owner),
        Some(json!({ "sms_receipts": false, "invoice_reminders": true, "invoice_reminder_template_id": id }))).await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = call(
        &app,
        Method::POST,
        &format!("{base}/message-previews"),
        Some(&owner),
        Some(json!({ "automatic": "invoice_reminder", "channel": "sms" })),
    )
    .await;
    assert!(
        body["data"]["body"]
            .as_str()
            .expect("body")
            .starts_with("Hello Nakato Grace"),
        "{body}"
    );

    // Sending with the default works without a plan.
    sqlx::query("INSERT INTO credit_accounts (organization_id, environment, kind, balance) VALUES ($1::uuid, 'sandbox', 'sms', 5)")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("credits");
    let (status, body) = call(&app, Method::POST, &format!("{base}/messages"), Some(&owner),
        Some(json!({ "channel": "sms", "to": "0772123456", "template_id": id,
            "variables": { "customer_name": "Jane", "business": "Shop", "amount": "5,000", "pay_link": "https://x" } }))).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // Control previews show "Your business".
    let (_, body) = call(
        &app,
        Method::POST,
        "/v1/admin/message-previews",
        Some(&admin),
        Some(json!({ "template_id": id })),
    )
    .await;
    assert!(
        body["data"]["body"]
            .as_str()
            .expect("body")
            .contains("Your business"),
        "{body}"
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_sets_bundle_prices(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@example.com", "platform_support").await;
    let base = format!("/v1/organizations/{org}");
    let on_sale = || async {
        let (_, body) = call(
            &app,
            Method::GET,
            &format!("{base}/credits"),
            Some(&owner),
            None,
        )
        .await;
        body["data"]["bundles"].as_array().expect("bundles").clone()
    };
    let sms_100 = |list: &[Value]| list.iter().find(|b| b["code"] == "sms_100").cloned();
    assert_eq!(
        sms_100(&on_sale().await).expect("seeded")["amount_minor"],
        5000
    );

    let change = json!({ "credits": 100, "amount_minor": 6000, "active": true });
    let (status, _) = call(
        &app,
        Method::PUT,
        "/v1/admin/credit-bundles/sms_100",
        Some(&support),
        Some(change.clone()),
    )
    .await;
    assert_ne!(status, StatusCode::OK, "support can't set prices");
    let (status, _) = call(
        &app,
        Method::PUT,
        "/v1/admin/credit-bundles/sms_100",
        Some(&admin),
        Some(json!({ "credits": 100, "amount_minor": 10, "active": true })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(
        &app,
        Method::PUT,
        "/v1/admin/credit-bundles/sms_100",
        Some(&admin),
        Some(change),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        sms_100(&on_sale().await).expect("listed")["amount_minor"],
        6000
    );

    // Off sale: hidden from businesses and refused when bought; still in Control.
    let (status, _) = call(
        &app,
        Method::PUT,
        "/v1/admin/credit-bundles/sms_100",
        Some(&admin),
        Some(json!({ "credits": 100, "amount_minor": 6000, "active": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(sms_100(&on_sale().await).is_none());
    let (status, _) = buy_bundle(
        &app,
        &owner,
        &base,
        "k-1",
        json!({ "bundle": "sms_100", "phone": "0772123456" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, body) = call(&app, Method::GET, "/v1/admin/credits", Some(&admin), None).await;
    let all = body["data"]["bundles"].as_array().expect("bundles").clone();
    assert_eq!(sms_100(&all).expect("kept")["active"], false);

    // New bundle; codes are unique.
    let new = json!({ "code": "sms_5000", "kind": "sms", "credits": 5000, "amount_minor": 180000 });
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/admin/credit-bundles",
        Some(&admin),
        Some(new.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/admin/credit-bundles",
        Some(&admin),
        Some(new),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(on_sale().await.iter().any(|b| b["code"] == "sms_5000"));
    let audited: Value = sqlx::query_scalar("SELECT metadata FROM audit_logs WHERE action = 'credit_bundle.updated' ORDER BY occurred_at LIMIT 1")
        .fetch_one(&pool)
        .await
        .expect("audit");
    assert_eq!(audited["before"]["amount_minor"], 5000);
    assert_eq!(audited["after"]["amount_minor"], 6000);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn invoices_paid_after_voiding_are_kept_or_refunded(pool: PgPool) {
    use kivanta_projects::Environment;

    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let mtn = std::sync::Arc::new(FakePayouts::default());
    let adapter = {
        let mtn = mtn.clone();
        move |e: Environment, _: kivanta_providers::ProviderId| {
            (e == Environment::Sandbox)
                .then(|| mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>)
        }
    };
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let invoices = format!("/v1/organizations/{org}/invoices");
    let account = |pool: PgPool, name: &'static str| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(SUM(amount_minor), 0)::bigint FROM ledger_entries WHERE account = $1",
        )
        .bind(name)
        .fetch_one(&pool)
        .await
        .expect("sum")
    };

    // Two invoices are paid while being voided.
    let mut voided = Vec::new();
    for (i, amount) in [(1, 100_000), (2, 20_000)] {
        let (_, body) = call(
            &app,
            Method::POST,
            &invoices,
            Some(&owner),
            Some(json!({
                "customer_name": "Late", "customer_phone": "0772123456",
                "items": [{ "description": "X", "quantity": 1, "unit_amount_minor": amount }]
            })),
        )
        .await;
        let id = body["data"]["id"].as_str().expect("id").to_owned();
        let slug = body["data"]["link_slug"].as_str().expect("slug").to_owned();
        let (status, body) = call(
            &app,
            Method::POST,
            &format!("/v1/public/payment-links/{slug}/payments"),
            None,
            Some(json!({ "phone": "0772123456", "idempotency_key": format!("late-{i}") })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let payment = body["data"]["id"].as_str().expect("id").to_owned();
        let (status, _) = call(
            &app,
            Method::POST,
            &format!("{invoices}/{id}/void"),
            Some(&owner),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        fake.outcomes.lock().expect("lock").insert(
            payment.clone(),
            kivanta_providers::ProviderOutcome::Successful {
                provider_reference: format!("FT-{i}"),
            },
        );
        voided.push((id, payment));
    }
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (first, first_payment) = voided[0].clone();
    let (second, _) = voided[1].clone();
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{invoices}/{first}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["status"], "void");
    assert_eq!(body["data"]["late_payment_state"], "awaiting", "{body}");
    assert_eq!(body["data"]["late_payment_id"], first_payment.as_str());
    let held_before = account(pool.clone(), "payee_pending").await;
    let fees_before = account(pool.clone(), "kivanta_fees").await;

    // Keep: a normal payment, decided once.
    let late = |id: &str| format!("{invoices}/{id}/late-payment");
    let (status, body) = call(
        &app,
        Method::POST,
        &late(&second),
        Some(&owner),
        Some(json!({ "decision": "keep" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["late_payment_state"], "kept");
    let (status, _) = call(
        &app,
        Method::POST,
        &late(&second),
        Some(&owner),
        Some(json!({ "decision": "refund" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // An undecided late payment must be decided on its invoice first.
    let (status, body) = idem_call(
        &app,
        &format!("/v1/organizations/{org}/payments/{first_payment}/refunds"),
        &owner,
        "late-1",
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("message")
            .contains("invoice")
    );

    // Refund from held money; MTN refuses, so the money comes back as available.
    let (_, gross, fee, net): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT 0::bigint, gross_minor, fee_minor, net_minor FROM settlement_items WHERE payment_id = $1::uuid",
    )
    .bind(&first_payment)
    .fetch_one(&pool)
    .await
    .expect("item");
    assert_eq!(gross, 100_000);
    let (status, body) = call(
        &app,
        Method::POST,
        &late(&first),
        Some(&owner),
        Some(json!({ "decision": "refund" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["late_payment_state"], "refunding");
    assert_eq!(
        account(pool.clone(), "payee_pending").await,
        held_before - net
    );
    assert_eq!(
        account(pool.clone(), "kivanta_fees").await,
        fees_before - fee
    );
    assert_eq!(account(pool.clone(), "refunds_in_progress").await, gross);
    mtn.reject.store(true, std::sync::atomic::Ordering::SeqCst);
    let s = kivanta_payments::refunds::process(&pool, &adapter)
        .await
        .expect("process");
    assert_eq!(s.failed, 1);
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{invoices}/{first}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["late_payment_state"], "refund_failed");
    assert_eq!(account(pool.clone(), "refunds_in_progress").await, 0);
    assert_eq!(account(pool.clone(), "payee_available").await, net);
    assert_eq!(account(pool.clone(), "kivanta_fees").await, fees_before);

    // Asked again: now from available money, and MTN pays the payer in full.
    mtn.reject.store(false, std::sync::atomic::Ordering::SeqCst);
    let (status, body) = call(
        &app,
        Method::POST,
        &late(&first),
        Some(&owner),
        Some(json!({ "decision": "refund" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(account(pool.clone(), "payee_available").await, 0);
    let s = kivanta_payments::refunds::process(&pool, &adapter)
        .await
        .expect("process");
    assert_eq!(s.sent, 1);
    let sent = mtn
        .transfers
        .lock()
        .expect("lock")
        .last()
        .cloned()
        .expect("transfer");
    assert_eq!(sent.amount.amount_minor, gross);
    let refund: String =
        sqlx::query_scalar("SELECT id::text FROM refunds WHERE status = 'submitted'")
            .fetch_one(&pool)
            .await
            .expect("refund");
    mtn.outcomes.lock().expect("lock").insert(
        refund,
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "R-1".into(),
        },
    );
    sqlx::query("UPDATE refunds SET next_attempt_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    let s = kivanta_payments::refunds::process(&pool, &adapter)
        .await
        .expect("process");
    assert_eq!(s.succeeded, 1);
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{invoices}/{first}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["late_payment_state"], "refunded");
    assert_eq!(account(pool.clone(), "refunded").await, gross);
    assert_eq!(account(pool.clone(), "refunds_in_progress").await, 0);
    let (status, _) = call(
        &app,
        Method::POST,
        &late(&first),
        Some(&owner),
        Some(json!({ "decision": "refund" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "refunded only once");

    // Once kept, a late payment is a normal payment: refundable in part.
    let (_, second_payment) = voided[1].clone();
    let (status, body) = idem_call(
        &app,
        &format!("/v1/organizations/{org}/payments/{second_payment}/refunds"),
        &owner,
        "kept-1",
        json!({ "amount_minor": 5_000 }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["status"], "queued");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/payments/{first_payment}"),
        Some(&owner),
        None,
    )
    .await;
    let statuses: Vec<&str> = body["data"]["refunds"]
        .as_array()
        .expect("refunds")
        .iter()
        .map(|r| r["status"].as_str().expect("status"))
        .collect();
    assert_eq!(
        statuses,
        ["failed", "succeeded"],
        "invoice refunds show on the payment"
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_settles_refunds_under_review(pool: PgPool) {
    use kivanta_projects::Environment;

    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let mtn = std::sync::Arc::new(FakePayouts::default());
    let adapter = {
        let mtn = mtn.clone();
        move |e: Environment, _: kivanta_providers::ProviderId| {
            (e == Environment::Sandbox)
                .then(|| mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>)
        }
    };
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let control = staff(&app, &pool, "staff@kivanta.test", "platform_super_admin").await;
    let invoices = format!("/v1/organizations/{org}/invoices");
    let (_, body) = call(
        &app,
        Method::POST,
        &invoices,
        Some(&owner),
        Some(json!({
            "customer_name": "Late", "customer_phone": "0772123456",
            "items": [{ "description": "X", "quantity": 1, "unit_amount_minor": 50_000 }]
        })),
    )
    .await;
    let invoice = body["data"]["id"].as_str().expect("id").to_owned();
    let slug = body["data"]["link_slug"].as_str().expect("slug").to_owned();
    let (_, body) = call(
        &app,
        Method::POST,
        &format!("/v1/public/payment-links/{slug}/payments"),
        None,
        Some(json!({ "phone": "0772123456", "idempotency_key": "late" })),
    )
    .await;
    let payment = body["data"]["id"].as_str().expect("id").to_owned();
    call(
        &app,
        Method::POST,
        &format!("{invoices}/{invoice}/void"),
        Some(&owner),
        None,
    )
    .await;
    fake.outcomes.lock().expect("lock").insert(
        payment,
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let late = format!("{invoices}/{invoice}/late-payment");
    let refund = |app: Router, owner: String, late: String| async move {
        let (status, body) = call(
            &app,
            Method::POST,
            &late,
            Some(&owner),
            Some(json!({ "decision": "refund" })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    };
    // MTN has no record of it on the last allowed try: the refund goes to review.
    let to_review = || async {
        kivanta_payments::refunds::process(&pool, &adapter)
            .await
            .expect("process");
        let id = sqlx::query_scalar::<_, String>(
            "SELECT id::text FROM refunds WHERE status = 'submitted'",
        )
        .fetch_one(&pool)
        .await
        .expect("id");
        mtn.outcomes
            .lock()
            .expect("lock")
            .insert(id.clone(), kivanta_providers::ProviderOutcome::Unknown);
        sqlx::query("UPDATE refunds SET attempts = 5, next_attempt_at = now() WHERE id = $1::uuid")
            .bind(&id)
            .execute(&pool)
            .await
            .expect("last try");
        let s = kivanta_payments::refunds::process(&pool, &adapter)
            .await
            .expect("process");
        assert_eq!(s.review, 1);
        id
    };
    refund(app.clone(), owner.clone(), late.clone()).await;
    let id = to_review().await;

    // Every super admin is alerted, in the same transaction as the change.
    let alerts: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE topic = 'control.alert.raised' ORDER BY created_at",
    )
    .fetch_all(&pool)
    .await
    .expect("alerts");
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0]["kind"], "refund_review");
    assert_eq!(alerts[0]["path"], "/admin/payouts");
    assert!(alerts[0]["detail"].as_str().expect("detail").contains(&id));

    // Owners can't see Control; staff see the refund under review first.
    let (status, _) = call(&app, Method::GET, "/v1/admin/refunds", Some(&owner), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = call(&app, Method::GET, "/v1/admin/refunds", Some(&control), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["status"], "review");
    assert_eq!(body["data"][0]["msisdn"], "256*******456");
    assert_eq!(body["data"][0]["invoice_number"], 1);

    // Marking it paid needs MTN's id and a note.
    let resolve = format!("/v1/admin/refunds/{id}/resolve");
    let (status, _) = call(
        &app,
        Method::POST,
        &resolve,
        Some(&control),
        Some(json!({ "decision": "paid", "note": "checked" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // Not sent: the money goes back and the owner can decide again.
    let (status, body) = call(
        &app,
        Method::POST,
        &resolve,
        Some(&control),
        Some(json!({ "decision": "failed", "note": "Not in MTN's statement" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{invoices}/{invoice}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["late_payment_state"], "refund_failed");
    let (status, _) = call(
        &app,
        Method::POST,
        &resolve,
        Some(&control),
        Some(json!({ "decision": "failed", "note": "again" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "only under review");

    // Second try, marked paid with MTN's id.
    refund(app.clone(), owner.clone(), late.clone()).await;
    let id = to_review().await;
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/refunds/{id}/resolve"),
        Some(&control),
        Some(
            json!({ "decision": "paid", "provider_reference": "MTN-123", "note": "In statement" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{invoices}/{invoice}"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(body["data"]["late_payment_state"], "refunded");
    let in_progress: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_minor), 0)::bigint FROM ledger_entries WHERE account = 'refunds_in_progress'",
    )
    .fetch_one(&pool)
    .await
    .expect("sum");
    assert_eq!(in_progress, 0);
    let audited: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action LIKE 'invoice.late_payment_refund%' AND actor_type = 'user' AND target_type = 'refund'",
    )
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(audited, 2, "staff decisions are audited under their name");

    // Tomorrow's reconciliation asks MTN about the paid refund too.
    use kivanta_payments::reconciliation;
    let networks = reconciliation::Networks {
        collection: Some(fake.clone() as std::sync::Arc<dyn kivanta_providers::MobileMoneyProvider>),
        payouts: Some(mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>),
        ..Default::default()
    };
    let tomorrow = chrono::Utc::now() + chrono::Duration::days(1);
    let refunds_check = |run: &reconciliation::ReconciliationRun| {
        let c = run
            .checks
            .iter()
            .find(|c| c.key == "refunds_confirmed")
            .expect("refunds check");
        (c.outcome, c.detail.clone())
    };
    mtn.outcomes.lock().expect("lock").insert(
        id.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "MTN-123".into(),
        },
    );
    let run = reconciliation::run(&pool, Environment::Sandbox, tomorrow, &networks, None)
        .await
        .expect("run");
    assert_eq!(
        refunds_check(&run),
        (
            reconciliation::CheckOutcome::Passed,
            "1 confirmed by MTN".into()
        )
    );
    mtn.outcomes.lock().expect("lock").insert(
        id.clone(),
        kivanta_providers::ProviderOutcome::Failed {
            reason: "REVERSED".into(),
        },
    );
    let run = reconciliation::run(&pool, Environment::Sandbox, tomorrow, &networks, None)
        .await
        .expect("run");
    assert_eq!(run.status, reconciliation::RunStatus::Mismatch);
    assert_eq!(refunds_check(&run).0, reconciliation::CheckOutcome::Failed);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn airtel_credentials_from_control(pool: PgPool) {
    let app = app(pool.clone());
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let url = "/v1/admin/providers/airtel_money_ug/sandbox/credentials";

    // Required the first time; PIN is 4 digits; other providers' fields refused.
    for bad in [
        json!({ "client_id": "airtel-id-111" }),
        json!({ "client_id": "airtel-id-111", "client_secret": "airtel-secret-222", "disbursement_pin": "12a4" }),
        json!({ "client_id": "airtel-id-111", "client_secret": "airtel-secret-222", "api_key": "x" }),
    ] {
        let (status, body) = call(&app, Method::PUT, url, Some(&admin), Some(bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let (status, body) = call(
        &app,
        Method::PUT,
        url,
        Some(&admin),
        Some(json!({
            "client_id": "airtel-id-111", "client_secret": "airtel-secret-222",
            "disbursement_pin": "4321", "message_signing": true,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["changed"].as_array().map(Vec::len), Some(4));

    // Secrets kept when left out; only what changed is recorded.
    let (status, body) = call(
        &app,
        Method::PUT,
        url,
        Some(&admin),
        Some(json!({ "message_signing": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["changed"], json!(["message_signing"]));

    let (settings, sealed): (Value, Vec<u8>) = sqlx::query_as(
        "SELECT settings, secrets_sealed FROM provider_credentials WHERE provider = 'airtel_money_ug'",
    )
    .fetch_one(&pool)
    .await
    .expect("row");
    assert_eq!(settings, json!({ "message_signing": false }));
    for secret in ["airtel-id-111", "airtel-secret-222", "4321"] {
        assert!(!sealed.windows(secret.len()).any(|w| w == secret.as_bytes()));
    }
    let (_, overview) = call(&app, Method::GET, "/v1/admin/providers", Some(&admin), None).await;
    let text = overview.to_string();
    for secret in ["airtel-id-111", "airtel-secret-222"] {
        assert!(!text.contains(secret), "secret leaked in overview");
    }
    let rows: Vec<&Value> = overview["data"]["connections"]
        .as_array()
        .expect("connections")
        .iter()
        .filter(|c| c["provider"] == "airtel_money_ug")
        .collect();
    assert_eq!(rows.len(), 2, "test and live");
    let sandbox = rows
        .iter()
        .find(|c| c["environment"] == "sandbox")
        .expect("sandbox");
    assert_eq!(sandbox["source"], "control");
    assert_eq!(sandbox["editable"], true);
    assert!(
        sandbox["detail"]
            .as_str()
            .expect("detail")
            .contains("openapiuat.airtel.ug")
    );

    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_logs WHERE action = 'provider_credentials.saved' ORDER BY occurred_at",
    )
    .fetch_all(&pool)
    .await
    .expect("audit");
    assert_eq!(audits.len(), 2);
    assert!(!audits[0].to_string().contains("airtel-secret-222"));

    let (status, _) = call(&app, Method::DELETE, url, Some(&admin), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// The fake collection provider, answering as Airtel.
struct AsAirtel(std::sync::Arc<FakeProvider>);

#[async_trait::async_trait]
impl kivanta_providers::MobileMoneyProvider for AsAirtel {
    fn id(&self) -> kivanta_providers::ProviderId {
        kivanta_providers::ProviderId::AirtelMoneyUg
    }
    async fn request_collection(
        &self,
        request: &kivanta_providers::CollectionRequest,
    ) -> Result<kivanta_providers::CollectionAccepted, kivanta_providers::ProviderError> {
        self.0.request_collection(request).await
    }
    async fn collection_status(
        &self,
        reference: &str,
    ) -> Result<kivanta_providers::ProviderOutcome, kivanta_providers::ProviderError> {
        self.0.collection_status(reference).await
    }
    fn verify_callback(
        &self,
        headers: &axum::http::HeaderMap,
        body: &[u8],
    ) -> Result<kivanta_providers::VerifiedCallback, kivanta_providers::ProviderError> {
        self.0.verify_callback(headers, body)
    }
    async fn account_holder(
        &self,
        msisdn: &kivanta_providers::Msisdn,
    ) -> Result<Option<kivanta_providers::AccountHolder>, kivanta_providers::ProviderError> {
        Ok(self
            .0
            .account_holder(msisdn)
            .await?
            .map(|_| kivanta_providers::AccountHolder {
                name: "Okello Airtel".into(),
            }))
    }
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn payouts_to_airtel_numbers(pool: PgPool) {
    use kivanta_projects::Environment;
    use kivanta_providers::ProviderId;

    let fake = std::sync::Arc::new(FakeProvider::default());
    let mut providers = fake_providers(&fake);
    providers.register(
        Environment::Sandbox,
        std::sync::Arc::new(AsAirtel(fake.clone())),
    );
    let app = app_with(pool.clone(), providers);
    let airtel = std::sync::Arc::new(FakePayouts::default());
    let mtn = std::sync::Arc::new(FakePayouts::default());
    let adapter = {
        let (airtel, mtn) = (airtel.clone(), mtn.clone());
        move |e: Environment, p: ProviderId| {
            (e == Environment::Sandbox).then(|| match p {
                ProviderId::AirtelMoneyUg => {
                    airtel.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>
                }
                ProviderId::MtnMomoUg => {
                    mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>
                }
            })
        }
    };
    let (dev, dev_org, project) = developer(&app, "dev@example.com", "Acme").await;
    // Payouts on request and free daily payouts (not on the free plan).
    subscribe(&pool, &dev_org, "scale").await;
    let account_url = format!("/v1/organizations/{dev_org}/payout-account?project_id={project}");

    // Neither network: refused before asking anyone.
    let (status, body) = call(
        &app,
        Method::PUT,
        &account_url,
        Some(&dev),
        Some(json!({ "phone": "0712345678" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(
        body.to_string().contains("MTN MoMo or Airtel Money"),
        "{body}"
    );
    // Airtel checks the number and gives its registered name.
    let (status, body) = call(
        &app,
        Method::PUT,
        &account_url,
        Some(&dev),
        Some(json!({ "phone": "0752604392" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["active"]["provider"], "airtel_money_ug");
    assert_eq!(body["data"]["active"]["account_name"], "Okello Airtel");
    let (status, body) = call(
        &app,
        Method::PUT,
        &account_url,
        Some(&dev),
        Some(json!({ "phone": "0752604999" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.to_string().contains("Airtel Money account"), "{body}");

    // The payout goes through Airtel, never MTN.
    seed_available(&pool, &dev_org, Some(&project), 25_000).await;
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{dev_org}/payouts?project_id={project}"),
        Some(&dev),
        Some(json!({ "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["provider"], "airtel_money_ug");
    assert_eq!(body["data"]["sent_minor"], 25_000, "no fee in the sandbox");
    let id = body["data"]["id"].as_str().expect("id").to_owned();
    let s = kivanta_payments::payouts::process(&pool, &adapter)
        .await
        .expect("process");
    assert_eq!(s.sent, 1);
    let sent = airtel.transfers.lock().expect("lock").clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].payee.as_str(), "256752604392");
    assert_eq!(sent[0].reference, id);
    assert!(mtn.transfers.lock().expect("lock").is_empty());
    airtel.outcomes.lock().expect("lock").insert(
        id.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "AM-1".into(),
        },
    );
    sqlx::query("UPDATE payouts SET next_attempt_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    let s = kivanta_payments::payouts::process(&pool, &adapter)
        .await
        .expect("process");
    assert_eq!(s.succeeded, 1);
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{dev_org}/payouts?project_id={project}"),
        Some(&dev),
        None,
    )
    .await;
    assert_eq!(body["data"]["payouts"][0]["status"], "succeeded");
    assert_eq!(body["data"]["payouts"][0]["provider_reference"], "AM-1");

    // Without an Airtel payout adapter the payout waits; nothing goes to MTN.
    seed_available(&pool, &dev_org, Some(&project), 20_000).await;
    call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{dev_org}/payouts?project_id={project}"),
        Some(&dev),
        Some(json!({ "environment": "sandbox" })),
    )
    .await;
    let mtn_only = {
        let mtn = mtn.clone();
        move |_: Environment, p: ProviderId| {
            (p == ProviderId::MtnMomoUg)
                .then(|| mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>)
        }
    };
    let s = kivanta_payments::payouts::process(&pool, &mtn_only)
        .await
        .expect("process");
    assert_eq!(s, kivanta_payments::payouts::ProcessSummary::default());
    assert!(mtn.transfers.lock().expect("lock").is_empty());

    // Tomorrow's reconciliation asks Airtel about the Airtel payout, not MTN.
    use kivanta_payments::reconciliation;
    let tomorrow = chrono::Utc::now() + chrono::Duration::days(1);
    let networks = reconciliation::Networks {
        collection: Some(fake.clone() as std::sync::Arc<dyn kivanta_providers::MobileMoneyProvider>),
        payouts: Some(mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>),
        airtel_collection: Some(
            fake.clone() as std::sync::Arc<dyn kivanta_providers::MobileMoneyProvider>
        ),
        airtel_payouts: Some(
            airtel.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>
        ),
    };
    let detail = |run: &reconciliation::ReconciliationRun, key: &str| {
        let c = run.checks.iter().find(|c| c.key == key).expect(key);
        (c.outcome, c.detail.clone())
    };
    let run = reconciliation::run(&pool, Environment::Sandbox, tomorrow, &networks, None)
        .await
        .expect("run");
    assert_eq!(
        run.status,
        reconciliation::RunStatus::Matched,
        "{:?}",
        run.checks
    );
    assert_eq!(
        detail(&run, "airtel_payouts_confirmed").1,
        "1 confirmed by Airtel"
    );
    assert_eq!(detail(&run, "payouts_confirmed").1, "0 confirmed by MTN");

    // Airtel without an adapter, while it has payouts: the run can't finish.
    let mtn_networks = reconciliation::Networks {
        airtel_collection: None,
        airtel_payouts: None,
        ..networks.clone()
    };
    let run = reconciliation::run(&pool, Environment::Sandbox, tomorrow, &mtn_networks, None)
        .await
        .expect("run");
    assert_eq!(run.status, reconciliation::RunStatus::Incomplete);
    assert_eq!(
        detail(&run, "airtel_payouts_confirmed"),
        (
            reconciliation::CheckOutcome::NotChecked,
            "Airtel is not set up for this environment".into()
        )
    );
    // Still incomplete hours after the first try: staff are alerted, once.
    let incomplete_alerts = || async {
        sqlx::query_scalar::<_, serde_json::Value>(
            "SELECT payload FROM outbox_events WHERE topic = 'control.alert.raised'
               AND payload->>'kind' = 'reconciliation_incomplete'",
        )
        .fetch_all(&pool)
        .await
        .expect("alerts")
    };
    assert!(
        incomplete_alerts().await.is_empty(),
        "not yet: just started"
    );
    sqlx::query("UPDATE reconciliation_runs SET first_started_at = now() - interval '4 hours'")
        .execute(&pool)
        .await
        .expect("older");
    for _ in 0..2 {
        reconciliation::run(&pool, Environment::Sandbox, tomorrow, &mtn_networks, None)
            .await
            .expect("run");
    }
    let alerts = incomplete_alerts().await;
    assert_eq!(alerts.len(), 1, "{alerts:?}");
    let text = alerts[0]["detail"].as_str().expect("detail");
    assert!(text.contains("after 4 hours"), "{text}");
    assert!(text.contains("Airtel is not set up"), "{text}");
    assert!(text.contains("Payouts are not paused"), "{text}");

    // Airtel reverses it: mismatch, and sandbox payouts pause.
    airtel.outcomes.lock().expect("lock").insert(
        id.clone(),
        kivanta_providers::ProviderOutcome::Failed {
            reason: "TF".into(),
        },
    );
    let run = reconciliation::run(&pool, Environment::Sandbox, tomorrow, &networks, None)
        .await
        .expect("run");
    assert_eq!(run.status, reconciliation::RunStatus::Mismatch);
    let (outcome, text) = detail(&run, "airtel_payouts_confirmed");
    assert_eq!(outcome, reconciliation::CheckOutcome::Failed);
    assert!(text.contains("not successful at Airtel"), "{text}");
    let paused: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM payout_environment_pauses WHERE environment = 'sandbox'",
    )
    .fetch_one(&pool)
    .await
    .expect("pauses");
    assert_eq!(paused, 1);

    // An environment with only Airtel set up is still reconciled by the worker.
    sqlx::query("DELETE FROM payout_environment_pauses")
        .execute(&pool)
        .await
        .expect("clear");
    sqlx::query("DELETE FROM reconciliation_runs")
        .execute(&pool)
        .await
        .expect("clear");
    let airtel_only = |e: Environment| match e {
        Environment::Sandbox => reconciliation::Networks {
            collection: None,
            payouts: None,
            ..networks.clone()
        },
        Environment::Live => reconciliation::Networks::default(),
    };
    let day = (chrono::Utc::now() + chrono::Duration::hours(3)).date_naive();
    let at3 = day.and_hms_opt(0, 0, 0).expect("t").and_utc();
    assert_eq!(
        reconciliation::run_due(&pool, at3, airtel_only)
            .await
            .expect("due")
            .len(),
        1
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn payouts_sent_to_review_alert_staff(pool: PgPool) {
    use kivanta_projects::Environment;

    let fake = std::sync::Arc::new(FakeProvider::default());
    let app = app_with(pool.clone(), fake_providers(&fake));
    let mtn = std::sync::Arc::new(FakePayouts::default());
    let send = {
        let mtn = mtn.clone();
        move |e: Environment, _: kivanta_providers::ProviderId| {
            (e == Environment::Sandbox)
                .then(|| mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>)
        }
    };
    let (dev, dev_org, project) = developer(&app, "dev@example.com", "Acme").await;
    // Payouts on request and free daily payouts (not on the free plan).
    subscribe(&pool, &dev_org, "scale").await;
    call(
        &app,
        Method::PUT,
        &format!("/v1/organizations/{dev_org}/payout-account?project_id={project}"),
        Some(&dev),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;
    seed_available(&pool, &dev_org, Some(&project), 20_000).await;
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{dev_org}/payouts?project_id={project}"),
        Some(&dev),
        Some(json!({ "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["data"]["id"].as_str().expect("id").to_owned();
    kivanta_payments::payouts::process(&pool, &send)
        .await
        .expect("send");

    // MTN has no record of it on the last allowed try.
    mtn.outcomes
        .lock()
        .expect("lock")
        .insert(id.clone(), kivanta_providers::ProviderOutcome::Unknown);
    sqlx::query("UPDATE payouts SET attempts = 5, next_attempt_at = now() WHERE id = $1::uuid")
        .bind(&id)
        .execute(&pool)
        .await
        .expect("last try");
    let s = kivanta_payments::payouts::process(&pool, &send)
        .await
        .expect("process");
    assert_eq!(s.review, 1);

    let alerts: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE topic = 'control.alert.raised'",
    )
    .fetch_all(&pool)
    .await
    .expect("alerts");
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0]["kind"], "payout_review");
    assert_eq!(alerts[0]["environment"], "sandbox");
    assert!(alerts[0]["detail"].as_str().expect("detail").contains(&id));
    // No payout-result email to the owner: the payout isn't finished.
    let finished: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM outbox_events WHERE topic = 'payouts.payout.finished'",
    )
    .fetch_one(&pool)
    .await
    .expect("finished");
    assert_eq!(finished, 0);

    // Only active super admins receive it.
    let boss = staff(&app, &pool, "boss@kivanta.test", "platform_super_admin").await;
    staff(&app, &pool, "help@kivanta.test", "platform_support").await;
    let to: Vec<String> = kivanta_payments::alerts::recipients(&pool)
        .await
        .expect("recipients")
        .into_iter()
        .map(|r| r.email)
        .collect();
    assert_eq!(to, vec!["boss@kivanta.test".to_owned()]);

    // Super admins set the phone that gets live alerts by SMS.
    let (_, body) = call(&app, Method::GET, "/v1/admin/staff", Some(&boss), None).await;
    let id_of = |email: &str| {
        body["data"]
            .as_array()
            .expect("staff")
            .iter()
            .find(|m| m["email"] == email)
            .expect(email)["user_id"]
            .as_str()
            .expect("id")
            .to_owned()
    };
    let (boss_id, help_id) = (id_of("boss@kivanta.test"), id_of("help@kivanta.test"));
    let phone_url = |id: &str| format!("/v1/admin/staff/{id}/alert-phone");
    let (status, _) = call(
        &app,
        Method::PUT,
        &phone_url(&boss_id),
        Some(&dev),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "not staff");
    let (status, body) = call(
        &app,
        Method::PUT,
        &phone_url(&boss_id),
        Some(&boss),
        Some(json!({ "phone": "12345" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = call(
        &app,
        Method::PUT,
        &phone_url(&help_id),
        Some(&boss),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "support staff get no alerts: {body}"
    );
    let (status, body) = call(
        &app,
        Method::PUT,
        &phone_url(&boss_id),
        Some(&boss),
        Some(json!({ "phone": "0772 123 456" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let me = body["data"]
        .as_array()
        .expect("staff")
        .iter()
        .find(|m| m["email"] == "boss@kivanta.test")
        .expect("boss")
        .clone();
    assert_eq!(me["alert_phone"], "256772123456");
    let r = kivanta_payments::alerts::recipients(&pool)
        .await
        .expect("recipients");
    assert_eq!(r[0].alert_phone.as_deref(), Some("256772123456"));
    let audited: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_logs WHERE action = 'platform.alert_phone_changed'",
    )
    .fetch_optional(&pool)
    .await
    .expect("audit");
    assert_eq!(
        audited.expect("audited")["phone_ending"],
        "456",
        "the full number is not in the audit log"
    );
    let (status, _) = call(
        &app,
        Method::PUT,
        &phone_url(&boss_id),
        Some(&boss),
        Some(json!({ "phone": null })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let r = kivanta_payments::alerts::recipients(&pool)
        .await
        .expect("recipients");
    assert_eq!(r[0].alert_phone, None);
}

/// Asserts a `plan_limit_reached` error and returns its details.
fn plan_limit(status: StatusCode, body: &Value) -> Value {
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"]["code"], "plan_limit_reached", "{body}");
    body["error"]["plan_limit"].clone()
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn plan_limits_on_create(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let post = |uri: String, body: Value| {
        let (app, owner) = (app.clone(), owner.clone());
        async move { call(&app, Method::POST, &uri, Some(&owner), Some(body)).await }
    };

    // Branches (starter: 1). Below and at the limit work; above is refused.
    let branches = format!("/v1/organizations/{org}/branches");
    let (status, body) = post(
        branches.clone(),
        json!({ "name": "Kikuubo", "location": "Kampala" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let first = body["data"]["id"].as_str().expect("id").to_owned();
    let (status, body) = post(
        branches.clone(),
        json!({ "name": "Ntinda", "location": "Kampala" }),
    )
    .await;
    let limit = plan_limit(status, &body);
    assert_eq!(limit["limit"], "branches");
    assert_eq!(
        (limit["current"].as_i64(), limit["max"].as_i64()),
        (Some(1), Some(1))
    );
    assert_eq!(limit["upgrade_to"], "Growth");
    // Archiving frees the slot; restoring the archived one is then refused.
    let (status, _) = post(
        format!("{branches}/{first}/status"),
        json!({ "status": "archived" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = post(
        branches.clone(),
        json!({ "name": "Ntinda", "location": "Kampala" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = post(
        format!("{branches}/{first}/status"),
        json!({ "status": "active" }),
    )
    .await;
    plan_limit(status, &body);

    // Payment links (starter: 5 active).
    let links = format!("/v1/organizations/{org}/payment-links");
    for i in 0..5 {
        let (status, body) = post(links.clone(), json!({ "title": format!("Link {i}") })).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (status, body) = post(links.clone(), json!({ "title": "Link 6" })).await;
    assert_eq!(plan_limit(status, &body)["limit"], "active_payment_links");

    // Invoices (starter: 20 a month).
    let invoices = format!("/v1/organizations/{org}/invoices");
    let invoice = json!({
        "customer_name": "Ann", "customer_phone": "0772123456",
        "items": [{ "description": "X", "quantity": 1, "unit_amount_minor": 1_000 }]
    });
    for _ in 0..20 {
        let (status, body) = post(invoices.clone(), invoice.clone()).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (status, body) = post(invoices.clone(), invoice.clone()).await;
    let limit = plan_limit(status, &body);
    assert_eq!(
        (limit["limit"].as_str(), limit["current"].as_i64()),
        (Some("invoices_per_month"), Some(20))
    );

    // Team (starter: 2, counting pending invitations): the owner plus one.
    let invitations = format!("/v1/organizations/{org}/invitations");
    let (status, body) = post(
        invitations.clone(),
        json!({ "email": "a@example.com", "role": "org_viewer" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = post(
        invitations.clone(),
        json!({ "email": "b@example.com", "role": "org_viewer" }),
    )
    .await;
    assert_eq!(plan_limit(status, &body)["limit"], "team_members");

    // Growth raises them; a later downgrade keeps what exists but blocks new ones.
    subscribe(&pool, &org, "growth").await;
    for name in ["Mukono", "Wandegeya", "Entebbe", "Jinja"] {
        let (status, body) =
            post(branches.clone(), json!({ "name": name, "location": "UG" })).await;
        assert_eq!(status, StatusCode::CREATED, "{name}: {body}");
    }
    let (status, body) = post(
        branches.clone(),
        json!({ "name": "Mbale", "location": "UG" }),
    )
    .await;
    assert_eq!(plan_limit(status, &body)["upgrade_to"], "Scale");
    let (status, body) = post(links.clone(), json!({ "title": "Link 6" })).await;
    assert_eq!(status, StatusCode::CREATED, "unlimited on growth: {body}");
    subscribe(&pool, &org, "starter").await;
    let (status, body) = call(&app, Method::GET, &branches, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK);
    let active = body["data"]
        .as_array()
        .expect("branches")
        .iter()
        .filter(|b| b["status"] == "active")
        .count();
    assert_eq!(active, 5, "nothing is archived or deleted on a downgrade");
    let (status, body) = post(
        branches.clone(),
        json!({ "name": "Mbale", "location": "UG" }),
    )
    .await;
    let limit = plan_limit(status, &body);
    assert_eq!(
        (limit["current"].as_i64(), limit["max"].as_i64()),
        (Some(5), Some(1))
    );
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/billing"),
        Some(&owner),
        None,
    )
    .await;
    let usage = body["data"]["usage"]
        .as_array()
        .expect("usage")
        .iter()
        .find(|u| u["limit"] == "branches")
        .expect("branches")
        .clone();
    assert_eq!(
        (usage["current"].as_i64(), usage["max"].as_i64()),
        (Some(5), Some(1))
    );

    // Enterprise: staff overrides beat the plan.
    subscribe(&pool, &org, "enterprise").await;
    let admin_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users LIMIT 1")
        .fetch_one(&pool)
        .await
        .expect("user");
    sqlx::query(
        "INSERT INTO organization_plan_overrides (organization_id, limits, updated_by)
         VALUES ($1::uuid, '{\"branches\": 6}', $2)",
    )
    .bind(&org)
    .bind(admin_id)
    .execute(&pool)
    .await
    .expect("override");
    let (status, body) = post(
        branches.clone(),
        json!({ "name": "Mbale", "location": "UG" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = post(
        branches.clone(),
        json!({ "name": "Gulu", "location": "UG" }),
    )
    .await;
    let limit = plan_limit(status, &body);
    assert_eq!(limit["max"].as_i64(), Some(6));

    // Developers: projects (starter: 1) and webhook endpoints (starter: 1).
    let (dev, dev_org, project) = developer(&app, "dev@example.com", "Acme").await;
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/projects",
        Some(&dev),
        Some(json!({ "organization_id": dev_org, "name": "Second" })),
    )
    .await;
    assert_eq!(plan_limit(status, &body)["limit"], "projects");
    let hooks = format!("/v1/projects/{project}/webhook-endpoints");
    let hook = json!({ "url": "https://example.com/hook", "environment": "sandbox" });
    let (status, body) = call(&app, Method::POST, &hooks, Some(&dev), Some(hook.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = call(&app, Method::POST, &hooks, Some(&dev), Some(hook)).await;
    assert_eq!(plan_limit(status, &body)["limit"], "webhook_endpoints");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn plan_windows_retention_and_rate(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let today = kivanta_payments::billing::kampala_today();
    let range = |path: &str, back: i64| {
        format!(
            "/v1/organizations/{org}/reports/{path}?from={}&to={today}",
            today - chrono::Duration::days(back - 1)
        )
    };
    // Starter: 90 days of report history, 30 days in a CSV export.
    for (path, ok, over, key) in [
        ("daily", 90, 91, "report_history_days"),
        ("transactions.csv", 30, 31, "csv_export_days"),
    ] {
        let (status, body) = call(&app, Method::GET, &range(path, ok), Some(&owner), None).await;
        assert_eq!(status, StatusCode::OK, "{path} at the limit: {body}");
        let (status, body) = call(&app, Method::GET, &range(path, over), Some(&owner), None).await;
        let limit = plan_limit(status, &body);
        assert_eq!(limit["limit"], key);
        assert_eq!(limit["upgrade_to"], "Growth");
    }
    subscribe(&pool, &org, "scale").await;
    let (status, body) = call(
        &app,
        Method::GET,
        &range("transactions.csv", 300),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "scale: no window: {body}");

    // Request logs: starter shows 7 days; the purge keeps a downgraded
    // organisation's old retention for 30 days.
    let (dev, dev_org, project) = developer(&app, "dev@example.com", "Acme").await;
    let (_, body) = call(
        &app,
        Method::POST,
        &format!("/v1/projects/{project}/api-keys"),
        Some(&dev),
        Some(json!({ "name": "Server", "environment": "sandbox" })),
    )
    .await;
    let secret = body["data"]["secret"].as_str().expect("secret").to_owned();
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/credentials/introspect",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    sqlx::query("UPDATE api_request_logs SET created_at = now() - interval '10 days'")
        .execute(&pool)
        .await
        .expect("age");
    let logs = format!("/v1/projects/{project}/request-logs");
    let (_, body) = call(&app, Method::GET, &logs, Some(&dev), None).await;
    assert_eq!(
        body["data"].as_array().expect("logs").len(),
        0,
        "hidden on starter"
    );
    sqlx::query(
        "INSERT INTO plan_changes (id, organization_id, from_plan, to_plan)
         VALUES (gen_random_uuid(), $1::uuid, 'growth', 'starter')",
    )
    .bind(&dev_org)
    .execute(&pool)
    .await
    .expect("change");
    let count = || async {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM api_request_logs")
            .fetch_one(&pool)
            .await
            .expect("count")
    };
    kivanta_payments::plan_limits::purge_request_logs(&pool)
        .await
        .expect("purge");
    assert_eq!(
        count().await,
        1,
        "growth's 30 days still apply after the downgrade"
    );
    sqlx::query("UPDATE plan_changes SET changed_at = now() - interval '31 days'")
        .execute(&pool)
        .await
        .expect("age");
    kivanta_payments::plan_limits::purge_request_logs(&pool)
        .await
        .expect("purge");
    assert_eq!(count().await, 0, "then starter's 7 days");

    // API rate per organisation: starter 60 a minute (one used above).
    let mut last = StatusCode::OK;
    for _ in 0..60 {
        last = call(
            &app,
            Method::GET,
            "/v1/credentials/introspect",
            Some(&secret),
            None,
        )
        .await
        .0;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn plan_fees_on_payments_and_payouts(pool: PgPool) {
    use kivanta_payments::payouts;
    use kivanta_projects::Environment;

    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));

    // The collection fee is fixed when the payment is created.
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/v1/organizations/{org}/payments"))
        .header("authorization", format!("Bearer {owner}"))
        .header("idempotency-key", "fee-1")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "amount_minor": 10_000, "phone": "0772123456", "description": "x" })
                .to_string(),
        ))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    assert_eq!(res.status(), StatusCode::CREATED);
    let body: Value =
        serde_json::from_slice(&res.into_body().collect().await.expect("body").to_bytes())
            .expect("json");
    let payment = body["data"]["id"].as_str().expect("id").to_owned();
    let bps: Option<i32> =
        sqlx::query_scalar("SELECT fee_basis_points FROM payments WHERE id = $1::uuid")
            .bind(&payment)
            .fetch_one(&pool)
            .await
            .expect("bps");
    assert_eq!(bps, Some(300), "starter");
    // A plan change before the payment settles does not change its fee.
    subscribe(&pool, &org, "scale").await;
    fake.outcomes.lock().expect("lock").insert(
        payment.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("settle");
    let (item_bps, fee): (i32, i64) = sqlx::query_as(
        "SELECT fee_basis_points, fee_minor FROM settlement_items WHERE payment_id = $1::uuid",
    )
    .bind(&payment)
    .fetch_one(&pool)
    .await
    .expect("item");
    assert_eq!((item_bps, fee), (300, 300));
    let ledger_fee: i64 = sqlx::query_scalar(
        "SELECT amount_minor FROM ledger_entries WHERE payment_id = $1::uuid AND account = 'kivanta_fees'",
    )
    .bind(&payment)
    .fetch_one(&pool)
    .await
    .expect("ledger");
    assert_eq!(
        ledger_fee, 300,
        "the ledger entry carries the fee fixed at creation"
    );

    // Payouts: Kivanta's fee by band and plan.
    let mtn = std::sync::Arc::new(FakePayouts::default());
    let adapter = {
        let mtn = mtn.clone();
        move |e: Environment, _: kivanta_providers::ProviderId| {
            (e == Environment::Sandbox)
                .then(|| mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>)
        }
    };
    let (dev, dev_org, project) = developer(&app, "dev@example.com", "Acme").await;
    call(
        &app,
        Method::PUT,
        &format!("/v1/organizations/{dev_org}/payout-account?project_id={project}"),
        Some(&dev),
        Some(json!({ "phone": "0772123456" })),
    )
    .await;
    let payouts_url = format!("/v1/organizations/{dev_org}/payouts?project_id={project}");
    let latest = || async {
        sqlx::query_as::<_, (String, i64, i64, String)>(
            "SELECT id::text, amount_minor, kivanta_fee_minor, trigger FROM payouts
              WHERE organization_id = $1::uuid ORDER BY created_at DESC LIMIT 1",
        )
        .bind(&dev_org)
        .fetch_one(&pool)
        .await
        .expect("payout")
    };
    let pay_out = |id: String| {
        let (pool, mtn, adapter) = (pool.clone(), mtn.clone(), adapter.clone());
        async move {
            payouts::process(&pool, &adapter).await.expect("send");
            mtn.outcomes.lock().expect("lock").insert(
                id,
                kivanta_providers::ProviderOutcome::Successful {
                    provider_reference: "MTN".into(),
                },
            );
            sqlx::query("UPDATE payouts SET next_attempt_at = now()")
                .execute(&pool)
                .await
                .expect("due");
            assert_eq!(
                payouts::process(&pool, &adapter)
                    .await
                    .expect("confirm")
                    .succeeded,
                1
            );
        }
    };
    let today = kivanta_payments::billing::kampala_today();
    let at10 = |days: i64| {
        (today + chrono::Duration::days(days))
            .and_hms_opt(7, 0, 0)
            .expect("time")
            .and_utc()
    };

    // Starter: the daily payout is charged (UGX 100,000 is in the 1,500 band).
    seed_available(&pool, &dev_org, Some(&project), 100_000).await;
    assert_eq!(
        payouts::schedule_due(&pool, at10(0))
            .await
            .expect("schedule"),
        1
    );
    let (id, amount, kfee, trigger) = latest().await;
    assert_eq!(
        (amount, kfee, trigger.as_str()),
        (100_000, 1_500, "scheduled")
    );
    pay_out(id.clone()).await;
    let (paid_out, kivanta): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount_minor) FILTER (WHERE account = 'payee_paid_out'), 0)::bigint,
                COALESCE(SUM(amount_minor) FILTER (WHERE account = 'kivanta_fees' AND kind = 'payout_fee'), 0)::bigint
           FROM ledger_entries WHERE payout_id = $1::uuid",
    )
    .bind(&id)
    .fetch_one(&pool)
    .await
    .expect("ledger");
    assert_eq!((paid_out, kivanta), (98_500, 1_500));
    // Starter cannot ask for a payout.
    seed_available(&pool, &dev_org, Some(&project), 50_000).await;
    let (status, body) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(json!({ "environment": "sandbox" })),
    )
    .await;
    assert_eq!(plan_limit(status, &body)["limit"], "payout_on_request");

    // Growth: daily payout free; on request charged (UGX 50,000: 1,000 band).
    subscribe(&pool, &dev_org, "growth").await;
    let (status, body) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(json!({ "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["kivanta_fee_minor"], 1_000);
    assert_eq!(body["data"]["sent_minor"], 49_000);
    pay_out(body["data"]["id"].as_str().expect("id").to_owned()).await;
    seed_available(&pool, &dev_org, Some(&project), 600_000).await;
    assert_eq!(
        payouts::schedule_due(&pool, at10(1))
            .await
            .expect("schedule"),
        1
    );
    let (id, amount, kfee, _) = latest().await;
    assert_eq!((amount, kfee), (600_000, 0), "growth: free daily payout");
    pay_out(id).await;

    // Scale: the first 2 payouts on request each day are free, then the fee.
    subscribe(&pool, &dev_org, "scale").await;
    sqlx::query("UPDATE payouts SET created_at = created_at - interval '2 days' WHERE trigger = 'requested'")
        .execute(&pool)
        .await
        .expect("yesterday");
    for expected in [0, 0, 2_500] {
        seed_available(&pool, &dev_org, Some(&project), 700_000).await;
        let (status, body) = call(
            &app,
            Method::POST,
            &payouts_url,
            Some(&dev),
            Some(json!({ "environment": "sandbox" })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["data"]["kivanta_fee_minor"], expected, "{body}");
        pay_out(body["data"]["id"].as_str().expect("id").to_owned()).await;
    }

    // A refused payout returns everything, fee included.
    seed_available(&pool, &dev_org, Some(&project), 30_000).await;
    let (_, body) = call(
        &app,
        Method::POST,
        &payouts_url,
        Some(&dev),
        Some(json!({ "environment": "sandbox" })),
    )
    .await;
    let failed = body["data"]["id"].as_str().expect("id").to_owned();
    assert_eq!(body["data"]["kivanta_fee_minor"], 1_000);
    payouts::process(&pool, &adapter).await.expect("send");
    mtn.outcomes.lock().expect("lock").insert(
        failed.clone(),
        kivanta_providers::ProviderOutcome::Failed {
            reason: "NO".into(),
        },
    );
    sqlx::query("UPDATE payouts SET next_attempt_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    payouts::process(&pool, &adapter).await.expect("fail");
    let fee_kept: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_entries WHERE payout_id = $1::uuid AND kind = 'payout_fee'",
    )
    .bind(&failed)
    .fetch_one(&pool)
    .await
    .expect("count");
    assert_eq!(fee_kept, 0);
    let run = kivanta_payments::reconciliation::run(
        &pool,
        Environment::Sandbox,
        chrono::Utc::now() + chrono::Duration::days(1),
        &kivanta_payments::reconciliation::Networks::default(),
        None,
    )
    .await
    .expect("run");
    let paid = run
        .checks
        .iter()
        .find(|c| c.key == "paid_out_matches")
        .expect("check");
    assert_eq!(
        paid.outcome,
        kivanta_payments::reconciliation::CheckOutcome::Passed,
        "{:?}",
        paid.detail
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn holding_period_is_earned_and_lost(pool: PgPool) {
    use kivanta_payments::settlement::hold_status;
    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let org_id: uuid::Uuid = org.parse().expect("org");
    let hold = || async {
        hold_status(&mut pool.acquire().await.expect("conn"), org_id)
            .await
            .expect("hold")
    };
    assert_eq!(hold().await.hold_hours, 48, "default");

    // One settled payment, then made to look live, old and large.
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/v1/organizations/{org}/payments"))
        .header("authorization", format!("Bearer {owner}"))
        .header("idempotency-key", "h-1")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "amount_minor": 10_000, "phone": "0772123456", "description": "x" })
                .to_string(),
        ))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    let body: Value =
        serde_json::from_slice(&res.into_body().collect().await.expect("body").to_bytes())
            .expect("json");
    let payment = body["data"]["id"].as_str().expect("id").to_owned();
    fake.outcomes.lock().expect("lock").insert(
        payment.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("settle");
    let age = |days: i64, gross: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE payments SET environment = 'live', completed_at = now() - make_interval(days => $1::int)")
                .bind(days as i32)
                .execute(&pool)
                .await
                .expect("age");
            sqlx::query("UPDATE settlement_items SET environment = 'live', gross_minor = $1, fee_minor = 0, net_minor = $1")
                .bind(gross)
                .execute(&pool)
                .await
                .expect("volume");
        }
    };
    age(59, 10_000_000).await;
    assert_eq!(hold().await.hold_hours, 48, "not 60 days yet");
    age(60, 9_999_999).await;
    assert_eq!(hold().await.hold_hours, 48, "not enough volume");
    age(60, 10_000_000).await;
    let earned = hold().await;
    assert_eq!((earned.hold_hours, earned.days_live), (24, Some(60)));

    // A risk flag opening drops it back at once; dismissing it restores it.
    sqlx::query(
        "INSERT INTO risk_flags (id, rule, dedupe_key, organization_id, environment, summary)
         VALUES (gen_random_uuid(), 'volume_spike', 'k', $1, 'live', 'x')",
    )
    .bind(org_id)
    .execute(&pool)
    .await
    .expect("flag");
    assert_eq!(hold().await.hold_hours, 48);
    sqlx::query("UPDATE risk_flags SET status = 'dismissed', reviewed_at = now()")
        .execute(&pool)
        .await
        .expect("dismiss");
    assert_eq!(hold().await.hold_hours, 24);

    // The plan has nothing to do with it.
    subscribe(&pool, &org, "scale").await;
    assert_eq!(hold().await.hold_hours, 24);
    subscribe(&pool, &org, "starter").await;
    assert_eq!(hold().await.hold_hours, 24);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn included_sms_credits_granted_used_first_and_expire(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "sms@example.com", "Sms Shop").await;
    sqlx::query("UPDATE organizations SET verification_status = 'verified' WHERE id = $1::uuid")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("verify");
    let base = format!("/v1/organizations/{org}");
    let december = chrono::NaiveDate::from_ymd_opt(2027, 12, 14).expect("date");
    let grant = |day| kivanta_payments::plan_limits::grant_included_sms(&pool, day);
    let balances = |app: &Router| {
        let app = app.clone();
        let owner = owner.clone();
        let base = base.clone();
        async move {
            let (_, body) = call(
                &app,
                Method::GET,
                &format!("{base}/credits"),
                Some(&owner),
                None,
            )
            .await;
            (
                body["data"]["balances"]["sms"].as_i64().expect("sms"),
                body["data"]["balances"]["sms_included"]
                    .as_i64()
                    .expect("included"),
            )
        }
    };

    // Starter includes none: nothing is created.
    assert_eq!(grant(december).await.expect("grant"), 0);
    assert_eq!(balances(&app).await, (0, 0));

    // Growth includes 200 a month, on top of 10 bought credits.
    subscribe(&pool, &org, "growth").await;
    sqlx::query("INSERT INTO credit_accounts (organization_id, environment, kind, balance) VALUES ($1::uuid, 'live', 'sms', 10)")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("bought");
    assert_eq!(grant(december).await.expect("grant"), 1);
    assert_eq!(grant(december).await.expect("again"), 0, "once a month");
    assert_eq!(balances(&app).await, (210, 200));

    // Messages use the included credits first.
    let sms = json!({ "channel": "sms", "to": "0772123456", "body": "a".repeat(200) });
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("{base}/messages"),
        Some(&owner),
        Some(sms),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(balances(&app).await, (208, 198));

    // A refused message gives them back to the included credits.
    let rows = kivanta_notifications::messages::claim_due(&pool, 10)
        .await
        .expect("claim");
    kivanta_notifications::messages::mark_failed(&pool, &rows[0], "refused")
        .await
        .expect("fail");
    assert_eq!(balances(&app).await, (210, 200));

    // Bought credits are kept apart from included ones (only bought ones can go to a project).
    let left: i32 = sqlx::query_scalar(
        "SELECT balance - included FROM credit_accounts WHERE organization_id = $1::uuid AND environment = 'live'",
    )
    .bind(&org)
    .fetch_one(&pool)
    .await
    .expect("purchased");
    assert_eq!(left, 10);

    // Next month: what's left expires and a fresh 200 is granted; bought credits stay.
    let january = chrono::NaiveDate::from_ymd_opt(2028, 1, 1).expect("date");
    assert_eq!(grant(january).await.expect("grant"), 1);
    assert_eq!(balances(&app).await, (210, 200));
    let reasons: Vec<(String, i32)> = sqlx::query_as(
        "SELECT reason, delta FROM credit_transactions
          WHERE organization_id = $1::uuid AND reason LIKE 'included%' ORDER BY created_at, reason",
    )
    .bind(&org)
    .fetch_all(&pool)
    .await
    .expect("history");
    assert_eq!(
        reasons,
        vec![
            ("included_grant".into(), 200),
            ("included_expiry".into(), -200),
            ("included_grant".into(), 200),
        ]
    );

    // Downgraded to starter: the rest expires and nothing new comes.
    subscribe(&pool, &org, "starter").await;
    let february = chrono::NaiveDate::from_ymd_opt(2028, 2, 3).expect("date");
    assert_eq!(grant(february).await.expect("grant"), 1);
    assert_eq!(balances(&app).await, (10, 0));
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_sets_plan_overrides_addons_and_hold(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "ent@example.com", "Big Co").await;
    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@example.com", "platform_support").await;
    let base = format!("/v1/admin/organizations/{org}");
    let plan = |token: &str| {
        let (app, base, token) = (app.clone(), base.clone(), token.to_owned());
        async move {
            call(
                &app,
                Method::GET,
                &format!("{base}/plan"),
                Some(&token),
                None,
            )
            .await
        }
    };

    let (status, body) = plan(&admin).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["effective"]["plan_code"], "starter");
    assert_eq!(body["data"]["hold"]["hold_hours"], 48);

    // Read-only staff can look but not change.
    let to_growth = json!({ "plan_code": "growth" });
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/plan"),
        Some(&support),
        Some(to_growth.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // A business owner can't use Control.
    let (status, _) = plan(&owner).await;
    assert_ne!(status, StatusCode::OK);

    // Add-ons only on growth.
    let one = json!({ "quantity": 1 });
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/plan/addons/extra_branch"),
        Some(&admin),
        Some(one.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/plan"),
        Some(&admin),
        Some(to_growth),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, body) = plan(&admin).await;
    let growth_branches = body["data"]["effective"]["limits"]["branches"]
        .as_i64()
        .expect("branches");
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/plan/addons/extra_branch"),
        Some(&admin),
        Some(one),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, body) = plan(&admin).await;
    assert_eq!(
        body["data"]["effective"]["limits"]["branches"],
        growth_branches + 1
    );
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/plan/addons/nope"),
        Some(&admin),
        Some(json!({ "quantity": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Enterprise: staff-only plan with custom terms.
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/plan"),
        Some(&admin),
        Some(json!({ "plan_code": "enterprise" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let terms = json!({
        "monthly_amount_minor": 500000, "collection_fee_bps": 200,
        "limits": { "branches": null, "projects": 40 }, "features": { "payout_on_request": true }
    });
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/plan/overrides"),
        Some(&admin),
        Some(terms),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, body) = plan(&admin).await;
    let effective = &body["data"]["effective"];
    assert!(effective.is_object(), "{body}");
    assert_eq!(effective["plan_code"], "enterprise");
    assert_eq!(effective["collection_fee_bps"], 200);
    assert_eq!(effective["limits"]["projects"], 40);
    assert!(effective["limits"]["branches"].is_null(), "unlimited");
    assert_eq!(effective["overridden"], true);
    let bad = json!({ "limits": { "rockets": 1 } });
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/plan/overrides"),
        Some(&admin),
        Some(bad),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/plan/overrides"),
        Some(&admin),
        Some(json!({ "collection_fee_bps": 5000 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Holding period: fixed with a note, then back to the earned rule.
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/hold"),
        Some(&admin),
        Some(json!({ "hold_hours": 24 })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "a note is required"
    );
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("{base}/hold"),
        Some(&admin),
        Some(json!({ "hold_hours": 24, "note": "long-standing customer" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, body) = plan(&admin).await;
    assert_eq!(body["data"]["hold"]["hold_hours"], 24);
    assert_eq!(body["data"]["hold"]["fixed_by_staff"], true);
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/hold"),
        Some(&admin),
        Some(json!({ "hold_hours": null })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("{base}/hold"),
        Some(&admin),
        Some(json!({ "hold_hours": null })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, body) = plan(&admin).await;
    assert_eq!(body["data"]["hold"]["hold_hours"], 48);

    // Every change is audited.
    let actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM audit_logs WHERE organization_id = $1::uuid")
            .bind(&org)
            .fetch_all(&pool)
            .await
            .expect("audit");
    for action in [
        "billing.plan_chosen",
        "plan.addon_set",
        "plan.overrides_set",
        "settlement.hold_set",
        "settlement.hold_cleared",
    ] {
        assert!(
            actions.iter().any(|a| a == action),
            "{action} in {actions:?}"
        );
    }
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn items_over_a_downgraded_limit_are_read_only(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "down@example.com", "Down Shop").await;
    subscribe(&pool, &org, "scale").await;
    let uri = format!("/v1/organizations/{org}/branches");
    let mut ids = Vec::new();
    for name in ["Kikuubo", "Ntinda", "Wandegeya"] {
        let (status, body) = call(
            &app,
            Method::POST,
            &uri,
            Some(&owner),
            Some(json!({ "name": name, "location": "Kampala" })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        ids.push(body["data"]["id"].as_str().expect("id").to_owned());
    }
    // Down to starter: nothing is deleted.
    subscribe(&pool, &org, "starter").await;
    let (_, body) = call(&app, Method::GET, &uri, Some(&owner), None).await;
    assert_eq!(body["data"].as_array().expect("list").len(), 3, "{body}");
    let edit = json!({ "name": "Renamed", "location": "Kampala" });
    // The oldest stays editable; the newer ones are read-only.
    let (status, body) = call(
        &app,
        Method::PATCH,
        &format!("{uri}/{}", ids[0]),
        Some(&owner),
        Some(edit.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = call(
        &app,
        Method::PATCH,
        &format!("{uri}/{}", ids[2]),
        Some(&owner),
        Some(edit.clone()),
    )
    .await;
    let limit = plan_limit(status, &body);
    assert_eq!(limit["limit"], "branches");
    assert_eq!(limit["upgrade_to"], "Growth");
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("message")
            .contains("read-only"),
        "{body}"
    );
    // Archiving is always allowed, and gets the organisation back under its limit.
    for id in &ids[1..] {
        let (status, body) = call(
            &app,
            Method::POST,
            &format!("{uri}/{id}/status"),
            Some(&owner),
            Some(json!({ "status": "archived" })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, body) = call(
        &app,
        Method::PATCH,
        &format!("{uri}/{}", ids[0]),
        Some(&owner),
        Some(edit),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn public_pricing_lists_plans_from_config(pool: PgPool) {
    let app = app(pool.clone());
    let (status, body) = call(&app, Method::GET, "/v1/public/pricing", None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let codes: Vec<&str> = body["data"]["plans"]
        .as_array()
        .expect("plans")
        .iter()
        .map(|p| p["code"].as_str().expect("code"))
        .collect();
    assert_eq!(codes, ["starter", "growth", "scale", "enterprise"]);
    assert_eq!(body["data"]["plans"][1]["collection_fee_bps"], 275);
    assert_eq!(body["data"]["payout_fee_bands"][0]["fee_minor"], 1000);
    assert_eq!(body["data"]["hold_hours_default"], 48);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn downgrade_hides_history_for_thirty_days(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "hist@example.com", "Hist Shop").await;
    let billing = format!("/v1/organizations/{org}/billing");
    let (_, body) = call(&app, Method::GET, &billing, Some(&owner), None).await;
    assert!(body["data"]["hidden_history"].is_null(), "{body}");

    // Moved from Scale down to Starter 10 days ago.
    subscribe(&pool, &org, "starter").await;
    sqlx::query(
        "INSERT INTO plan_changes (id, organization_id, from_plan, to_plan, changed_at)
         VALUES ($1, $2::uuid, 'scale', 'starter', now() - interval '10 days')",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(&org)
    .execute(&pool)
    .await
    .expect("change");
    let (_, body) = call(&app, Method::GET, &billing, Some(&owner), None).await;
    assert_eq!(
        body["data"]["hidden_history"]["from_plan_name"], "Scale",
        "{body}"
    );

    // Older reports are refused with a note that the data is kept.
    let today = kivanta_payments::billing::kampala_today();
    let uri = format!(
        "/v1/organizations/{org}/reports/daily?from={}&to={today}",
        today - chrono::Duration::days(120)
    );
    let (status, body) = call(&app, Method::GET, &uri, Some(&owner), None).await;
    plan_limit(status, &body);
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("msg")
            .contains("Older history is kept"),
        "{body}"
    );

    // Back up: everything shows again and the notice goes.
    subscribe(&pool, &org, "scale").await;
    let (status, body) = call(&app, Method::GET, &uri, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, body) = call(&app, Method::GET, &billing, Some(&owner), None).await;
    assert!(body["data"]["hidden_history"].is_null(), "{body}");

    // A downgrade more than 30 days ago no longer shows a notice.
    subscribe(&pool, &org, "starter").await;
    sqlx::query("UPDATE plan_changes SET changed_at = now() - interval '31 days' WHERE organization_id = $1::uuid")
        .bind(&org)
        .execute(&pool)
        .await
        .expect("age");
    let (_, body) = call(&app, Method::GET, &billing, Some(&owner), None).await;
    assert!(body["data"]["hidden_history"].is_null(), "{body}");
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn contact_form_reaches_staff(pool: PgPool) {
    let app = app(pool.clone());
    let message = json!({
        "name": "Sarah Namubiru",
        "email": "Sarah@Example.com",
        "phone": "0772 418 093",
        "business": "Kisenyi Shoes",
        "topic": "pricing",
        "message": "Can I pay for Growth yearly with Airtel?",
    });
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/public/contact",
        None,
        Some(message),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");

    // Stored, and staff are alerted by email only.
    let alert: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE topic = 'control.alert.raised'",
    )
    .fetch_one(&pool)
    .await
    .expect("alert queued");
    assert_eq!(alert["kind"], "contact_request");
    assert!(
        alert["detail"]
            .as_str()
            .expect("detail")
            .contains("Can I pay for Growth")
    );

    // Bots that fill the hidden field get the same answer, but nothing is stored.
    let bot = json!({"name": "x", "email": "bot@example.com", "topic": "other",
        "message": "buy cheap followers now", "website": "http://spam.example"});
    let (status, _) = call(&app, Method::POST, "/v1/public/contact", None, Some(bot)).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let invalid = json!({"name": "", "email": "nope", "topic": "pricing", "message": "short"});
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/public/contact",
        None,
        Some(invalid),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let fields: Vec<&str> = body["error"]["details"]
        .as_array()
        .expect("details")
        .iter()
        .map(|d| d["field"].as_str().expect("field"))
        .collect();
    assert_eq!(fields, ["name", "email", "message"]);

    // Only staff can read the inbox.
    let customer = register(&app, "customer@example.com").await;
    let (status, _) = call(
        &app,
        Method::GET,
        "/v1/admin/contact-requests",
        Some(&customer),
        None,
    )
    .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status}"
    );

    let admin = staff(&app, &pool, "admin@example.com", "platform_super_admin").await;
    let (status, body) = call(
        &app,
        Method::GET,
        "/v1/admin/contact-requests",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["total"], 1, "the bot message was dropped");
    assert_eq!(body["data"]["items"][0]["email"], "sarah@example.com");

    // Thirty more, inserted directly (the public form is limited per address).
    for n in 0..30 {
        let topic = if n % 3 == 0 {
            "partnerships"
        } else {
            "support"
        };
        sqlx::query(
            "INSERT INTO contact_requests (id, name, email, topic, message, created_at)
             VALUES ($1, $2, $3, $4, $5, now() + make_interval(secs => $6))",
        )
        .bind(uuid::Uuid::now_v7())
        .bind(format!("Person {n}"))
        .bind(format!("p{n}@example.com"))
        .bind(topic)
        .bind(format!("Message number {n} about 100% uptime"))
        .bind(f64::from(n + 1))
        .execute(&pool)
        .await
        .expect("insert");
    }
    let page = |q: &str| format!("/v1/admin/contact-requests?{q}");
    let (_, body) = call(&app, Method::GET, &page("page_size=25"), Some(&admin), None).await;
    assert_eq!(body["data"]["total"], 31);
    assert_eq!(body["data"]["items"].as_array().expect("items").len(), 25);
    assert_eq!(
        body["data"]["items"][0]["name"], "Person 29",
        "newest first"
    );
    let (_, body) = call(
        &app,
        Method::GET,
        &page("page_size=25&page=2"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(body["data"]["items"].as_array().expect("items").len(), 6);
    assert_eq!(body["data"]["items"][5]["email"], "sarah@example.com");

    let (_, body) = call(
        &app,
        Method::GET,
        &page("topic=partnerships"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(body["data"]["total"], 10);
    // Search is literal: `%` and `_` don't act as wildcards.
    let (_, body) = call(
        &app,
        Method::GET,
        &page("q=number%2012%20"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(body["data"]["total"], 1);
    let (_, body) = call(&app, Method::GET, &page("q=100%25"), Some(&admin), None).await;
    assert_eq!(body["data"]["total"], 30);
    let (_, body) = call(&app, Method::GET, &page("q=_"), Some(&admin), None).await;
    assert_eq!(body["data"]["total"], 0);

    // Mark several handled at once.
    let ids: Vec<serde_json::Value> = body_ids(&app, &admin, &page("topic=partnerships")).await;
    let mark = "/v1/admin/contact-requests/mark-handled";
    let (status, body) = call(
        &app,
        Method::POST,
        mark,
        Some(&admin),
        Some(json!({"ids": ids})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["updated"], 10);
    let (_, body) = call(
        &app,
        Method::POST,
        mark,
        Some(&admin),
        Some(json!({"ids": ids})),
    )
    .await;
    assert_eq!(body["data"]["updated"], 0, "already handled");
    let (status, _) = call(
        &app,
        Method::POST,
        mark,
        Some(&admin),
        Some(json!({"ids": []})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (_, body) = call(&app, Method::GET, &page(""), Some(&admin), None).await;
    assert_eq!(body["data"]["counts"], json!({"open": 21, "handled": 10}));
    assert_eq!(body["data"]["total"], 21);
    let (_, body) = call(
        &app,
        Method::GET,
        &page("status=handled"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(body["data"]["total"], 10);
    assert!(body["data"]["items"][0]["handled_at"].is_string());
    let open = "/v1/admin/contact-requests/open-count";
    let (_, body) = call(&app, Method::GET, open, Some(&admin), None).await;
    assert_eq!(body["data"]["open"], 21);
}

async fn body_ids(app: &axum::Router, token: &str, path: &str) -> Vec<serde_json::Value> {
    let (_, body) = call(app, Method::GET, path, Some(token), None).await;
    body["data"]["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|m| m["id"].clone())
        .collect()
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn account_profile_password_and_sessions(pool: PgPool) {
    let app = app(pool.clone());
    let first = register(&app, "me@example.com").await;
    let login = |password: &'static str| {
        let app = app.clone();
        async move {
            call(
                &app,
                Method::POST,
                "/v1/auth/login",
                None,
                Some(json!({ "email": "me@example.com", "password": password })),
            )
            .await
        }
    };
    let (_, body) = login("correct horse battery staple").await;
    let second = body["data"]["token"].as_str().expect("token").to_owned();
    let (_, body) = login("correct horse battery staple").await;
    let third = body["data"]["token"].as_str().expect("token").to_owned();

    // Profile.
    let (status, body) = call(
        &app,
        Method::PATCH,
        "/v1/me",
        Some(&first),
        Some(json!({ "full_name": "  ", "phone": "abc" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = call(
        &app,
        Method::PATCH,
        "/v1/me",
        Some(&first),
        Some(json!({ "full_name": " Amina Nakato ", "phone": "+256 772 123456" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["full_name"], "Amina Nakato");
    assert_eq!(body["data"]["phone"], "+256 772 123456");
    let (_, body) = call(
        &app,
        Method::PATCH,
        "/v1/me",
        Some(&first),
        Some(json!({ "full_name": "Amina Nakato", "phone": "" })),
    )
    .await;
    assert_eq!(body["data"]["phone"], Value::Null, "empty phone removes it");

    // Sessions: three, the caller's marked current.
    let (status, body) = call(&app, Method::GET, "/v1/me/sessions", Some(&first), None).await;
    assert_eq!(status, StatusCode::OK);
    let list = body["data"].as_array().expect("sessions");
    assert_eq!(list.len(), 3);
    assert_eq!(list.iter().filter(|s| s["current"] == true).count(), 1);
    let other_id = list.iter().find(|s| s["current"] == false).expect("other")["id"]
        .as_str()
        .expect("id")
        .to_owned();

    // Someone else can't sign out my session.
    let stranger = register(&app, "stranger@example.com").await;
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/me/sessions/{other_id}/revoke"),
        Some(&stranger),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/me/sessions/{other_id}/revoke"),
        Some(&first),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = call(&app, Method::GET, "/v1/me/sessions", Some(&first), None).await;
    assert_eq!(body["data"].as_array().expect("sessions").len(), 2);

    // Password change: wrong current password, weak new one, then success.
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/me/password",
        Some(&first),
        Some(json!({ "current_password": "not my password", "new_password": "a brand new long passphrase" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body["error"]["details"][0]["field"], "current_password",
        "{body}"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/me/password",
        Some(&first),
        Some(
            json!({ "current_password": "correct horse battery staple", "new_password": "short" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/me/password",
        Some(&first),
        Some(json!({ "current_password": "correct horse battery staple", "new_password": "a brand new long passphrase" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["other_sessions_signed_out"], 1);
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&first), None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the session that changed it stays signed in"
    );
    for token in [&second, &third] {
        let (status, _) = call(&app, Method::GET, "/v1/me", Some(token), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, _) = login("correct horse battery staple").await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "old password no longer works"
    );
    let (status, _) = login("a brand new long passphrase").await;
    assert_eq!(status, StatusCode::OK);

    // Sign out everywhere else.
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/me/sessions/revoke-others",
        Some(&first),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["signed_out"], 1);
    let (_, body) = call(&app, Method::GET, "/v1/me/sessions", Some(&first), None).await;
    assert_eq!(body["data"].as_array().expect("sessions").len(), 1);

    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_logs WHERE action IN
           ('user.profile_updated', 'user.password_changed', 'user.session_revoked', 'user.sessions_revoked')",
    )
    .fetch_all(&pool)
    .await
    .expect("audit");
    for a in [
        "user.profile_updated",
        "user.password_changed",
        "user.session_revoked",
        "user.sessions_revoked",
    ] {
        assert!(actions.iter().any(|x| x == a), "{a} audited");
    }
}

async fn idem_call(
    app: &Router,
    uri: &str,
    token: &str,
    idem: &str,
    body: Value,
) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("idempotency-key", idem)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    let status = res.status();
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn payments_are_refunded_in_full_or_part_with_approval(pool: PgPool) {
    use kivanta_projects::Environment;

    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let mtn = std::sync::Arc::new(FakePayouts::default());
    let adapter = {
        let mtn = mtn.clone();
        move |e: Environment, _: kivanta_providers::ProviderId| {
            (e == Environment::Sandbox)
                .then(|| mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>)
        }
    };
    let sum = |pool: PgPool, name: &'static str| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(SUM(amount_minor), 0)::bigint FROM ledger_entries WHERE account = $1",
        )
        .bind(name)
        .fetch_one(&pool)
        .await
        .expect("sum")
    };
    let held_matches_ledger = |pool: PgPool| async move {
        let (held, ledger): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COALESCE(SUM(net_minor - refunded_minor), 0)::bigint
                       FROM settlement_items WHERE released_at IS NULL),
                    (SELECT COALESCE(SUM(amount_minor), 0)::bigint
                       FROM ledger_entries WHERE account = 'payee_pending')",
        )
        .fetch_one(&pool)
        .await
        .expect("held");
        assert_eq!(held, ledger, "held money matches the ledger");
    };

    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let (_, link) = invite(&app, &pool, &owner, &org, "admin@example.com", "org_admin").await;
    let admin = register(&app, "admin@example.com").await;
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/invitations/accept",
        Some(&admin),
        Some(json!({ "token": link })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let member = register(&app, "outsider@example.com").await;

    // Two successful dashboard payments: UGX 100,000 and UGX 600,000.
    let payments = format!("/v1/organizations/{org}/payments");
    let mut ids = Vec::new();
    for (i, amount) in [(1, 100_000), (2, 600_000)] {
        let (status, body) = idem_call(
            &app,
            &payments,
            &owner,
            &format!("pay-{i}"),
            json!({ "amount_minor": amount, "phone": "0772123456", "description": "Order" }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let id = body["data"]["id"].as_str().expect("id").to_owned();
        fake.outcomes.lock().expect("lock").insert(
            id.clone(),
            kivanta_providers::ProviderOutcome::Successful {
                provider_reference: format!("FT-{i}"),
            },
        );
        ids.push(id);
    }
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let refund_uri = |p: &str| format!("{payments}/{p}/refunds");
    let (small, large) = (ids[0].clone(), ids[1].clone());
    let fees_before = sum(pool.clone(), "kivanta_fees").await;

    // Outsiders can't refund; the key is required.
    let (status, _) = idem_call(&app, &refund_uri(&small), &member, "r-0", json!({})).await;
    assert!(
        matches!(status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND),
        "outsiders can't refund: {status}"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        &refund_uri(&small),
        Some(&owner),
        Some(json!({})),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "Idempotency-Key is required"
    );

    // Partial refund from held money; Kivanta returns its fee in proportion.
    let (status, body) = idem_call(
        &app,
        &refund_uri(&small),
        &owner,
        "r-1",
        json!({ "amount_minor": 30_000, "reason": "One item returned" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["status"], "queued");
    assert_eq!(body["data"]["amount"]["amount_minor"], 30_000);
    let first = body["data"]["id"].as_str().expect("id").to_owned();
    let (status, body) = idem_call(
        &app,
        &refund_uri(&small),
        &owner,
        "r-1",
        json!({ "amount_minor": 30_000 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "replay");
    assert_eq!(body["data"]["id"], first.as_str());
    let (status, _) = idem_call(
        &app,
        &refund_uri(&small),
        &owner,
        "r-1",
        json!({ "amount_minor": 10_000 }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "key reused for a different refund"
    );
    let (status, body) = idem_call(
        &app,
        &refund_uri(&small),
        &owner,
        "r-2",
        json!({ "amount_minor": 70_001 }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    held_matches_ledger(pool.clone()).await;

    // The rest (no amount): the last refund takes the remaining fee.
    let (status, body) = idem_call(&app, &refund_uri(&small), &admin, "r-2", json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["amount"]["amount_minor"], 70_000);
    let (status, _) = idem_call(&app, &refund_uri(&small), &owner, "r-3", json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT, "already refunded in full");
    let small_fee: i64 =
        sqlx::query_scalar("SELECT fee_minor FROM settlement_items WHERE payment_id = $1::uuid")
            .bind(&small)
            .fetch_one(&pool)
            .await
            .expect("fee");
    assert_eq!(
        sum(pool.clone(), "kivanta_fees").await,
        fees_before - small_fee,
        "the whole fee comes back over the two refunds"
    );
    held_matches_ledger(pool.clone()).await;

    // Above the threshold: waits for a second owner or admin.
    let (status, body) = idem_call(
        &app,
        &refund_uri(&large),
        &owner,
        "r-4",
        json!({ "amount_minor": 550_000 }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["status"], "awaiting_approval");
    let waiting = body["data"]["id"].as_str().expect("id").to_owned();
    let email = kivanta_payments::refunds::approval_email(&pool, waiting.parse().expect("uuid"))
        .await
        .expect("approval email")
        .expect("awaiting");
    assert_eq!(
        email.recipients,
        vec![("admin@example.com".to_owned(), "Test User".to_owned())],
        "every other owner or admin, never the requester"
    );
    assert_eq!(email.amount_minor, 550_000);
    assert_eq!(
        outbox_count(&pool, "payments.refund.approval_needed").await,
        1
    );
    let decide = |id: &str| format!("/v1/organizations/{org}/refunds/{id}/decision");
    let (status, _) = call(
        &app,
        Method::POST,
        &decide(&waiting),
        Some(&owner),
        Some(json!({ "decision": "approve" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "not by the person who asked");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/refunds?status=awaiting_approval"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().expect("list").len(), 1);
    assert_eq!(body["data"][0]["requested_by_you"], false);

    // Rejected: the money goes back to the held money and can be asked for again.
    let (status, body) = call(
        &app,
        Method::POST,
        &decide(&waiting),
        Some(&admin),
        Some(json!({ "decision": "reject" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "rejected");
    assert!(
        kivanta_payments::refunds::approval_email(&pool, waiting.parse().expect("uuid"))
            .await
            .expect("approval email")
            .is_none(),
        "nothing to send once decided"
    );
    held_matches_ledger(pool.clone()).await;
    let (status, body) = idem_call(&app, &refund_uri(&large), &owner, "r-5", json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["amount"]["amount_minor"], 600_000);
    let approved = body["data"]["id"].as_str().expect("id").to_owned();
    let (status, body) = call(
        &app,
        Method::POST,
        &decide(&approved),
        Some(&admin),
        Some(json!({ "decision": "approve" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["status"], "queued");
    assert_eq!(body["data"]["decided_by_name"], "Test User");

    // The worker sends all three; MTN confirms them.
    let s = kivanta_payments::refunds::process(&pool, &adapter)
        .await
        .expect("process");
    assert_eq!(s.sent, 3);
    let sent: Vec<String> =
        sqlx::query_scalar("SELECT id::text FROM refunds WHERE status = 'submitted'")
            .fetch_all(&pool)
            .await
            .expect("sent");
    for (i, id) in sent.into_iter().enumerate() {
        mtn.outcomes.lock().expect("lock").insert(
            id,
            kivanta_providers::ProviderOutcome::Successful {
                provider_reference: format!("R-{i}"),
            },
        );
    }
    sqlx::query("UPDATE refunds SET next_attempt_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    let s = kivanta_payments::refunds::process(&pool, &adapter)
        .await
        .expect("process");
    assert_eq!(s.succeeded, 3);
    assert_eq!(sum(pool.clone(), "refunded").await, 700_000);
    assert_eq!(sum(pool.clone(), "refunds_in_progress").await, 0);
    held_matches_ledger(pool.clone()).await;

    let (_, body) = call(
        &app,
        Method::GET,
        &format!("{payments}/{small}"),
        Some(&owner),
        None,
    )
    .await;
    let refunds = body["data"]["refunds"].as_array().expect("refunds");
    assert_eq!(refunds.len(), 2);
    assert!(refunds.iter().all(|r| r["status"] == "succeeded"));
    assert_eq!(refunds[0]["reason"], "One item returned");

    // Nothing left on hold to release for fully refunded payments.
    sqlx::query("UPDATE settlement_items SET available_at = now() - interval '1 minute'")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::settlement::release_due(&pool)
        .await
        .expect("release");
    assert_eq!(sum(pool.clone(), "payee_pending").await, 0);
    assert!(sum(pool.clone(), "payee_available").await >= 0);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn developers_refund_with_the_api_and_get_webhooks(pool: PgPool) {
    use kivanta_projects::Environment;

    let fake = std::sync::Arc::new(FakeProvider::default());
    let providers = fake_providers(&fake);
    let app = app_with(pool.clone(), fake_providers(&fake));
    let mtn = std::sync::Arc::new(FakePayouts::default());
    let adapter = {
        let mtn = mtn.clone();
        move |e: Environment, _: kivanta_providers::ProviderId| {
            (e == Environment::Sandbox)
                .then(|| mtn.clone() as std::sync::Arc<dyn kivanta_providers::PayoutProvider>)
        }
    };
    let (owner, _org, project) = developer(&app, "dev@example.com", "Acme").await;
    let (other, _, other_project) = developer(&app, "other@example.com", "Other").await;
    let key = sandbox_key(&app, &owner, &project).await;
    let other_key = sandbox_key(&app, &other, &other_project).await;
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/projects/{project}/webhook-endpoints"),
        Some(&owner),
        Some(json!({ "url": "https://example.com/hook", "environment": "sandbox" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (_, body) = pay(
        &app,
        &key,
        Some("o-1"),
        json!({ "amount_minor": 5000, "currency": "UGX", "phone": "0772123456", "description": "Fees" }),
    )
    .await;
    let payment = body["data"]["id"].as_str().expect("id").to_owned();
    let uri = format!("/v1/payments/{payment}/refunds");
    let (status, body) = idem_call(&app, &uri, &key, "k-0", json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT, "not succeeded yet");
    assert_eq!(body["error"]["code"], "precondition_failed");

    fake.outcomes.lock().expect("lock").insert(
        payment.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "FT-1".into(),
        },
    );
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");

    let (status, _) = idem_call(&app, &uri, &other_key, "k-1", json!({})).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "other projects can't refund it"
    );
    let (status, body) = idem_call(
        &app,
        &uri,
        &key,
        "k-1",
        json!({ "amount_minor": 2000, "reason": "Duplicate charge" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["requested_by_name"], Value::Null);
    let refund = body["data"]["id"].as_str().expect("id").to_owned();

    let s = kivanta_payments::refunds::process(&pool, &adapter)
        .await
        .expect("process");
    assert_eq!(s.sent, 1);
    mtn.outcomes.lock().expect("lock").insert(
        refund.clone(),
        kivanta_providers::ProviderOutcome::Successful {
            provider_reference: "R-1".into(),
        },
    );
    sqlx::query("UPDATE refunds SET next_attempt_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::refunds::process(&pool, &adapter)
        .await
        .expect("process");

    let (status, body) = call(&app, Method::GET, &uri, Some(&key), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"][0]["status"], "succeeded");
    assert_eq!(body["data"][0]["provider_reference"], "R-1");
    let (event, data_id): (String, String) = sqlx::query_as(
        "SELECT event_type, payload->'data'->>'id' FROM webhook_deliveries WHERE refund_id = $1::uuid",
    )
    .bind(&refund)
    .fetch_one(&pool)
    .await
    .expect("webhook");
    assert_eq!(event, "refund.succeeded");
    assert_eq!(data_id, refund);
    let actor: String =
        sqlx::query_scalar("SELECT actor_type FROM audit_logs WHERE action = 'refund.requested'")
            .fetch_one(&pool)
            .await
            .expect("audit");
    assert_eq!(actor, "api_credential");

    // Above the threshold: a key's refund waits for the owner; the owner's own
    // goes straight out, as nobody else in the organisation could approve it.
    let mut big = Vec::new();
    for i in 2..=3 {
        let (_, body) = pay(
            &app,
            &key,
            Some(&format!("o-{i}")),
            json!({ "amount_minor": 600_000, "currency": "UGX", "phone": "0772123456", "description": "Car" }),
        )
        .await;
        let id = body["data"]["id"].as_str().expect("id").to_owned();
        fake.outcomes.lock().expect("lock").insert(
            id.clone(),
            kivanta_providers::ProviderOutcome::Successful {
                provider_reference: format!("FT-{i}"),
            },
        );
        big.push(id);
    }
    sqlx::query("UPDATE payments SET next_check_at = now()")
        .execute(&pool)
        .await
        .expect("due");
    kivanta_payments::engine::reconcile_due(&pool, &providers, 10)
        .await
        .expect("reconcile");
    let (status, body) = idem_call(
        &app,
        &format!("/v1/payments/{}/refunds", big[0]),
        &key,
        "k-2",
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["data"]["status"], "awaiting_approval");
    let (status, body) = idem_call(
        &app,
        &format!("/v1/organizations/{_org}/payments/{}/refunds", big[1]),
        &owner,
        "d-1",
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        body["data"]["status"], "queued",
        "single owner: no second approver"
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn email_change_needs_both_addresses(pool: PgPool) {
    let app = app(pool.clone());
    let token = register(&app, "old@example.com").await;
    register(&app, "taken@example.com").await;
    let ask = |body: Value| {
        let app = app.clone();
        let token = token.clone();
        async move {
            call(
                &app,
                Method::POST,
                "/v1/me/email-change",
                Some(&token),
                Some(body),
            )
            .await
        }
    };
    let (status, _) =
        ask(json!({ "new_email": "new@example.com", "password": "wrong password!!" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = ask(
        json!({ "new_email": "Taken@Example.com", "password": "correct horse battery staple" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "address in use");
    let (status, _) =
        ask(json!({ "new_email": "OLD@example.com", "password": "correct horse battery staple" }))
            .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "same address");

    // Ask, then ask again: only the latest change and its links count.
    let (status, _) = ask(
        json!({ "new_email": "first@example.com", "password": "correct horse battery staple" }),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, body) = ask(
        json!({ "new_email": " New@Example.com ", "password": "correct horse battery staple" }),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["data"]["new_email"], "new@example.com");
    let id: uuid::Uuid = body["data"]["id"]
        .as_str()
        .expect("id")
        .parse()
        .expect("uuid");
    assert_eq!(
        outbox_count(&pool, "identity.email_change.requested").await,
        2
    );
    let mut conn = pool.acquire().await.expect("conn");
    let stale = kivanta_identity::email_change::prepare_emails(&mut conn, id)
        .await
        .expect("prepare")
        .expect("pending");
    let m = kivanta_identity::email_change::prepare_emails(&mut conn, id)
        .await
        .expect("prepare")
        .expect("pending");
    drop(conn);
    assert_eq!(
        (m.old_email.as_str(), m.new_email.as_str()),
        ("old@example.com", "new@example.com")
    );
    let confirm = |t: String| {
        let app = app.clone();
        async move {
            call(
                &app,
                Method::POST,
                "/v1/auth/email-change/confirm",
                None,
                Some(json!({ "token": t })),
            )
            .await
        }
    };
    let (status, _) = confirm(stale.new_token.clone()).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a resend replaces earlier links"
    );

    // The new address alone isn't enough.
    let (status, body) = confirm(m.new_token.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["address"], "new");
    assert_eq!(body["data"]["completed"], false);
    let (_, body) = call(&app, Method::GET, "/v1/me", Some(&token), None).await;
    assert_eq!(body["data"]["user"]["email"], "old@example.com");
    let (_, body) = call(&app, Method::GET, "/v1/me/email-change", Some(&token), None).await;
    assert_eq!(body["data"]["new_confirmed"], true);
    assert_eq!(body["data"]["old_confirmed"], false);

    // The current address confirms: the email changes and counts as verified.
    let (status, body) = confirm(m.old_token.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["completed"], true);
    let (_, body) = call(&app, Method::GET, "/v1/me", Some(&token), None).await;
    assert_eq!(body["data"]["user"]["email"], "new@example.com");
    assert!(body["data"]["user"]["email_verified_at"].is_string());
    let (_, body) = call(&app, Method::GET, "/v1/me/email-change", Some(&token), None).await;
    assert_eq!(body["data"], Value::Null);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/login",
        None,
        Some(json!({ "email": "new@example.com", "password": "correct horse battery staple" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "signs in with the new address");

    // "This wasn't me": the current address cancels with its link.
    let (status, body) = ask(
        json!({ "new_email": "attacker@example.com", "password": "correct horse battery staple" }),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let id: uuid::Uuid = body["data"]["id"]
        .as_str()
        .expect("id")
        .parse()
        .expect("uuid");
    let mut conn = pool.acquire().await.expect("conn");
    let m = kivanta_identity::email_change::prepare_emails(&mut conn, id)
        .await
        .expect("prepare")
        .expect("pending");
    drop(conn);
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/email-change/cancel",
        None,
        Some(json!({ "token": m.new_token })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "only the current address can cancel by link"
    );
    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/auth/email-change/cancel",
        None,
        Some(json!({ "token": m.old_token.clone() })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = confirm(m.old_token).await;
    assert_eq!(status, StatusCode::CONFLICT, "cancelled links stop working");
    let (_, body) = call(&app, Method::GET, "/v1/me", Some(&token), None).await;
    assert_eq!(body["data"]["user"]["email"], "new@example.com");
    let (status, _) = call(
        &app,
        Method::DELETE,
        "/v1/me/email-change",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn security_alerts_for_new_devices_and_password_changes(pool: PgPool) {
    let app = app(pool.clone());
    let login_from = |ua: &'static str| {
        let app = app.clone();
        async move {
            let req = Request::builder()
                .method(Method::POST)
                .uri("/v1/auth/login")
                .header("content-type", "application/json")
                .header("user-agent", ua)
                .body(Body::from(
                    json!({ "email": "me@example.com", "password": "correct horse battery staple" })
                        .to_string(),
                ))
                .expect("request");
            let res = app.oneshot(req).await.expect("response");
            assert_eq!(res.status(), StatusCode::OK);
            let bytes = res.into_body().collect().await.expect("body").to_bytes();
            let body: Value = serde_json::from_slice(&bytes).expect("json");
            body["data"]["token"].as_str().expect("token").to_owned()
        }
    };
    let alerts = |pool: PgPool, kind: &'static str| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM outbox_events
              WHERE topic = 'identity.security_alert' AND payload->>'kind' = $1",
        )
        .bind(kind)
        .fetch_one(&pool)
        .await
        .expect("count")
    };
    register(&app, "me@example.com").await;
    assert_eq!(
        alerts(pool.clone(), "new_sign_in").await,
        0,
        "registering isn't a sign-in alert"
    );

    let phone = "Mozilla/5.0 (Linux; Android 14) Chrome/131.0 Mobile Safari/537.36";
    let token = login_from(phone).await;
    assert_eq!(alerts(pool.clone(), "new_sign_in").await, 1, "new device");
    login_from(phone).await;
    assert_eq!(
        alerts(pool.clone(), "new_sign_in").await,
        1,
        "known device: no email"
    );
    login_from("Mozilla/5.0 (Windows NT 10.0) Firefox/133.0").await;
    assert_eq!(alerts(pool.clone(), "new_sign_in").await, 2);

    let (status, _) = call(
        &app,
        Method::POST,
        "/v1/me/password",
        Some(&token),
        Some(json!({ "current_password": "correct horse battery staple", "new_password": "a brand new long passphrase" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(alerts(pool.clone(), "password_changed").await, 1);
    let (ip, ua): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT payload->>'ip_address', payload->>'user_agent' FROM outbox_events
          WHERE topic = 'identity.security_alert' AND payload->>'kind' = 'new_sign_in' LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .expect("payload");
    assert_eq!(ua.as_deref(), Some(phone));
    let _ = ip;
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_cases_assignments_and_notes(pool: PgPool) {
    let fake = std::sync::Arc::new(FakeProvider::default());
    let app = app_with(pool.clone(), fake_providers(&fake));
    let admin = staff(&app, &pool, "admin@kivanta.test", "platform_super_admin").await;
    let support = staff(&app, &pool, "support@kivanta.test", "platform_support").await;
    let (owner, org) = business(&app, "shop@example.com", "Shop").await;
    let user_id = |email: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, uuid::Uuid>("SELECT id FROM users WHERE email = $1")
                .bind(email)
                .fetch_one(&pool)
                .await
                .expect("user")
        }
    };
    let support_id = user_id("support@kivanta.test").await;

    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/v1/organizations/{org}/payments"))
        .header("authorization", format!("Bearer {owner}"))
        .header("idempotency-key", "case-1")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "amount_minor": 25000, "phone": "0772123456", "description": "Sugar" })
                .to_string(),
        ))
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    assert_eq!(res.status(), StatusCode::CREATED);
    let payment: uuid::Uuid = sqlx::query_scalar("SELECT id FROM payments LIMIT 1")
        .fetch_one(&pool)
        .await
        .expect("payment");

    // Businesses can't see Control casework at all.
    let (status, _) = call(&app, Method::GET, "/v1/admin/cases", Some(&owner), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Support logs a case against the payment; it links the organisation too.
    let new_case = |reference: &str| {
        json!({
            "category": "payment_not_received", "channel": "phone",
            "subject": "Paid but shop says no money", "description": "Customer called at 10:00.",
            "contact_name": "Okello", "contact_phone": "0772 123 456",
            "payment_reference": reference,
        })
    };
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/admin/cases",
        Some(&support),
        Some(new_case("not-a-payment")),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/admin/cases",
        Some(&support),
        Some(new_case(&payment.to_string().to_uppercase())),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let case_id = body["data"]["id"].as_str().expect("id").to_owned();

    let (status, body) = call(&app, Method::GET, "/v1/admin/cases", Some(&support), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["active"], 1);
    assert_eq!(body["data"]["mine"], 1, "assigned to whoever logged it");
    let row = &body["data"]["cases"][0];
    assert_eq!(row["organization_name"], "Shop");
    assert_eq!(row["assigned_to_name"], "Test User");
    assert!(row["reference"].as_str().expect("ref").starts_with("CASE-"));

    let (status, body) = call(
        &app,
        Method::GET,
        &format!("/v1/admin/cases/{case_id}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["payment"]["amount_minor"], 25000, "{body}");
    assert!(
        body["data"]["payment"]["payer"]
            .as_str()
            .expect("payer")
            .starts_with("256*******")
    );

    // Notes are staff-only, append-only and kept out of the audit metadata.
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/work/case/{case_id}/notes"),
        Some(&support),
        Some(json!({ "body": "Asked MTN for the statement." })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/work/case/{case_id}/notes"),
        Some(&support),
        Some(json!({ "body": "  " })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        sqlx::query("DELETE FROM staff_notes")
            .execute(&pool)
            .await
            .is_err(),
        "notes can't be deleted"
    );
    let leaked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE metadata::text LIKE '%statement%'",
    )
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(leaked, 0);

    // The admin hands it to support explicitly; reassigning to the same person
    // is a no-op, and support is emailed only when someone else assigns.
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/v1/admin/work/case/{case_id}/assignee"),
        Some(&admin),
        Some(json!({ "assigned_to": user_id("admin@kivanta.test").await })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/v1/admin/work/case/{case_id}/assignee"),
        Some(&admin),
        Some(json!({ "assigned_to": support_id })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(outbox_count(&pool, "control.work.assigned").await, 1);
    let email = kivanta_payments::casework::assignment_email(
        &pool,
        kivanta_payments::casework::WorkTarget::Case,
        case_id.parse().expect("uuid"),
        support_id,
    )
    .await
    .expect("email")
    .expect("still assigned");
    assert_eq!(email.email, "support@kivanta.test");
    assert!(email.title.contains("Paid but shop says no money"));

    // Only active staff can be assigned.
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/v1/admin/work/case/{case_id}/assignee"),
        Some(&admin),
        Some(json!({ "assigned_to": user_id("shop@example.com").await })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, body) = call(
        &app,
        Method::GET,
        "/v1/admin/work/mine",
        Some(&support),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"].as_array().expect("items").len(), 1);
    assert_eq!(body["data"][0]["path"], format!("/admin/cases/{case_id}"));
    let (_, body) = call(&app, Method::GET, "/v1/admin/work/case", Some(&admin), None).await;
    assert_eq!(body["data"][0]["note_count"], 1);
    assert_eq!(body["data"][0]["assigned_to"], support_id.to_string());

    // Resolving needs a resolution; a resolved case leaves My work.
    let url = format!("/v1/admin/cases/{case_id}");
    let (status, _) = call(
        &app,
        Method::PATCH,
        &url,
        Some(&support),
        Some(json!({ "status": "resolved" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(
        &app,
        Method::PATCH,
        &url,
        Some(&support),
        Some(json!({ "status": "resolved", "priority": "high",
                     "resolution": "MTN shows it paid; the shop confirmed after checking." })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, body) = call(&app, Method::GET, &url, Some(&admin), None).await;
    assert_eq!(body["data"]["status"], "resolved");
    assert_eq!(body["data"]["priority"], "high");
    assert_eq!(body["data"]["resolved_by_name"], "Test User");
    let (_, body) = call(
        &app,
        Method::GET,
        "/v1/admin/work/mine",
        Some(&support),
        None,
    )
    .await;
    assert_eq!(body["data"].as_array().expect("items").len(), 0);
    assert!(
        kivanta_payments::casework::assignment_email(
            &pool,
            kivanta_payments::casework::WorkTarget::Case,
            case_id.parse().expect("uuid"),
            support_id,
        )
        .await
        .expect("email")
        .is_none(),
        "no email for a finished case"
    );
    // Finished items can't be reassigned; reopening clears the resolution.
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/v1/admin/work/case/{case_id}/assignee"),
        Some(&admin),
        Some(json!({ "assigned_to": support_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &app,
        Method::PATCH,
        &url,
        Some(&admin),
        Some(json!({ "status": "open" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = call(&app, Method::GET, &url, Some(&admin), None).await;
    assert_eq!(body["data"]["resolution"], Value::Null);

    // Every step is in the audit log under the case.
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_logs WHERE target_type = 'case' ORDER BY occurred_at",
    )
    .fetch_all(&pool)
    .await
    .expect("audit");
    for a in [
        "case.opened",
        "work.note_added",
        "work.assigned",
        "case.resolved",
        "case.reopened",
    ] {
        assert!(actions.iter().any(|x| x == a), "{a} in {actions:?}");
    }

    // Unknown items are 404s; queue items of other kinds work the same way.
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/work/payout/{}/notes", uuid::Uuid::nil()),
        Some(&support),
        Some(json!({ "body": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn owners_require_two_factor_for_their_organisation(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "owner@example.com", "Shop").await;
    let member = register(&app, "cashier@example.com").await;
    let id_of = |email: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, uuid::Uuid>("SELECT id FROM users WHERE email = $1")
                .bind(email)
                .fetch_one(&pool)
                .await
                .expect("user")
        }
    };
    let owner_id = id_of("owner@example.com").await;
    let member_id = id_of("cashier@example.com").await;
    sqlx::query(
        "INSERT INTO organization_members (organization_id, user_id, role_id, status)
         SELECT $1, $2, id, 'active' FROM roles WHERE key = 'org_admin'",
    )
    .bind(uuid::Uuid::parse_str(&org).expect("org"))
    .bind(member_id)
    .execute(&pool)
    .await
    .expect("member");
    let url = format!("/v1/organizations/{org}/security");
    let on = json!({ "mfa_required": true });

    // Admins can't change it; owners need their own two-factor first.
    let (status, _) = call(&app, Method::PUT, &url, Some(&member), Some(on.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call(&app, Method::PUT, &url, Some(&owner), Some(on.clone())).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    mfa_on(&pool, owner_id).await;
    let (status, body) = call(&app, Method::PUT, &url, Some(&owner), Some(on.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["mfa_required"], true);
    // Saving again changes nothing and doesn't email twice.
    call(&app, Method::PUT, &url, Some(&owner), Some(on.clone())).await;
    assert_eq!(
        outbox_count(&pool, "organizations.organization.mfa_required").await,
        1
    );
    let email =
        kivanta_organizations::security::mfa_required_email(&pool, org.parse().expect("org"))
            .await
            .expect("email")
            .expect("required");
    assert_eq!(
        email.recipients,
        vec![("cashier@example.com".to_owned(), "Test User".to_owned())]
    );

    let (_, body) = call(&app, Method::GET, &url, Some(&owner), None).await;
    assert_eq!(body["data"]["active_members"], 2);
    assert_eq!(body["data"]["members_without_mfa"], 1);
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}/members"),
        Some(&owner),
        None,
    )
    .await;
    let cashier = body["data"]
        .as_array()
        .expect("members")
        .iter()
        .find(|m| m["email"] == "cashier@example.com")
        .cloned()
        .expect("cashier");
    assert_eq!(cashier["mfa_enabled"], false);

    // The member without two-factor is refused everywhere in the organisation,
    // but still signs in and sees why.
    for path in [
        format!("/v1/organizations/{org}"),
        format!("/v1/organizations/{org}/payments"),
    ] {
        let (status, body) = call(&app, Method::GET, &path, Some(&member), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(body["error"]["code"], "mfa_required", "{path}");
    }
    let (status, body) = call(&app, Method::GET, "/v1/me", Some(&member), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["data"]["memberships"][0]["organization"]["mfa_required"],
        true
    );
    mfa_on(&pool, member_id).await;
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}"),
        Some(&member),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Nobody can turn two-factor off while it is required.
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/me/mfa/disable",
        Some(&member),
        Some(json!({ "password": "correct horse battery staple", "code": "000000" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("message")
            .contains("Shop requires two-factor")
    );

    // Turning it off is audited and lets everyone back in.
    let (status, body) = call(
        &app,
        Method::PUT,
        &url,
        Some(&owner),
        Some(json!({ "mfa_required": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["mfa_required"], false);
    assert!(
        kivanta_organizations::security::mfa_required_email(&pool, org.parse().expect("org"))
            .await
            .expect("email")
            .is_none(),
        "no email once it's off again"
    );
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_logs WHERE action LIKE 'organization.mfa%' ORDER BY occurred_at",
    )
    .fetch_all(&pool)
    .await
    .expect("audit");
    assert_eq!(
        actions,
        ["organization.mfa_required", "organization.mfa_not_required"]
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn people_choose_which_routine_emails_they_get(pool: PgPool) {
    use kivanta_identity::notification_prefs::{NotificationCategory, email_allowed_sql};
    let app = app(pool.clone());
    let (owner, _org) = business(&app, "prefs@example.com", "Prefs Shop").await;
    let url = "/v1/me/notifications";

    // Owners get payout results and refund approvals, all on by default.
    let (status, body) = call(&app, Method::GET, url, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"],
        json!([
            { "category": "payout_results", "email": true },
            { "category": "refund_approvals", "email": true },
        ])
    );

    // Turning one off is kept and audited.
    let (status, body) = call(
        &app,
        Method::PUT,
        url,
        Some(&owner),
        Some(json!({ "category": "payout_results", "email": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["email"], false);
    assert_eq!(body["data"][1]["email"], true);
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'user.notifications_updated'",
    )
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(audited, 1);

    // The worker's recipient queries leave them out of that kind only.
    let allowed = |category| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, bool>(&format!(
                "SELECT {} FROM users u WHERE u.email = 'prefs@example.com'",
                email_allowed_sql("u.id", category)
            ))
            .fetch_one(&pool)
            .await
            .expect("allowed")
        }
    };
    assert!(!allowed(NotificationCategory::PayoutResults).await);
    assert!(allowed(NotificationCategory::RefundApprovals).await);

    // Kinds that don't apply are refused; staff get work assignments.
    let (status, _) = call(
        &app,
        Method::PUT,
        url,
        Some(&owner),
        Some(json!({ "category": "work_assignments", "email": false })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let admin = staff(&app, &pool, "staff-prefs@kivanta.test", "platform_support").await;
    let (_, body) = call(&app, Method::GET, url, Some(&admin), None).await;
    assert_eq!(
        body["data"],
        json!([{ "category": "work_assignments", "email": true }])
    );
}

/// GET returning raw bytes (for downloads).
async fn download(app: &Router, uri: &str, token: &str) -> (StatusCode, Vec<u8>) {
    let req = Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .expect("request");
    let res = app.clone().oneshot(req).await.expect("response");
    let status = res.status();
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    (status, bytes.to_vec())
}

fn zip_names(bytes: Vec<u8>) -> Vec<String> {
    let archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut names: Vec<String> = archive.file_names().map(str::to_owned).collect();
    names.sort();
    names
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn people_export_their_data_and_close_accounts(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, org) = business(&app, "closer@example.com", "Closing Shop").await;

    // A personal export: one at a time, built by the worker, downloadable.
    let (status, body) = call(&app, Method::POST, "/v1/me/exports", Some(&owner), None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = body["data"]["id"].as_str().expect("id").to_owned();
    let (status, _) = call(&app, Method::POST, "/v1/me/exports", Some(&owner), None).await;
    assert_eq!(status, StatusCode::CONFLICT, "one export at a time");
    let ready = kivanta_payments::exports::build(&pool, id.parse().expect("id"))
        .await
        .expect("build")
        .expect("email");
    assert_eq!(ready.email, "closer@example.com");
    let (_, body) = call(&app, Method::GET, "/v1/me/exports", Some(&owner), None).await;
    assert_eq!(body["data"][0]["status"], "ready");
    let (status, bytes) = download(&app, &format!("/v1/me/exports/{id}/download"), &owner).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        zip_names(bytes),
        ["README.txt", "account.json", "activity.csv", "sessions.csv"]
    );

    // An organisation export, owners only.
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{org}/exports"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let org_export = body["data"]["id"].as_str().expect("id").to_owned();
    kivanta_payments::exports::build(&pool, org_export.parse().expect("id"))
        .await
        .expect("build");
    let (status, bytes) = download(
        &app,
        &format!("/v1/organizations/{org}/exports/{org_export}/download"),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(zip_names(bytes).contains(&"payments.csv".to_owned()));
    let (status, _) = download(
        &app,
        &format!("/v1/me/exports/{org_export}/download"),
        &owner,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "not a personal export");

    // The only owner can't close their account while the shop is open.
    let close_me = json!({ "password": "correct horse battery staple" });
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/me/close",
        Some(&owner),
        Some(close_me.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("msg")
            .contains("only owner of Closing Shop")
    );

    // Closing the shop: nothing blocks it; the name must be typed.
    let close_url = format!("/v1/organizations/{org}/close");
    let (_, body) = call(&app, Method::GET, &close_url, Some(&owner), None).await;
    assert_eq!(body["data"]["blockers"], json!([]));
    let (status, _) = call(
        &app,
        Method::POST,
        &close_url,
        Some(&owner),
        Some(json!({ "password": "correct horse battery staple", "confirm_name": "Wrong" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(
        &app,
        Method::POST,
        &close_url,
        Some(&owner),
        Some(json!({ "password": "correct horse battery staple", "confirm_name": "closing shop" })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/v1/organizations/{org}"),
        Some(&owner),
        None,
    )
    .await;
    assert_ne!(status, StatusCode::OK, "a closed organisation is locked");

    // Control still lists it, marked closed and by whom; it can't be suspended.
    let admin = staff(
        &app,
        &pool,
        "closure-staff@kivanta.test",
        "platform_super_admin",
    )
    .await;
    let (_, body) = call(
        &app,
        Method::GET,
        "/v1/admin/organizations",
        Some(&admin),
        None,
    )
    .await;
    let row = body["data"]
        .as_array()
        .expect("list")
        .iter()
        .find(|r| r["organization"]["id"] == org.as_str())
        .expect("closed organisation listed")
        .clone();
    assert!(row["closed_at"].is_string());
    let (status, body) = call(
        &app,
        Method::GET,
        &format!("/v1/admin/organizations/{org}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["closed_by_name"], "Test User");
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/admin/organizations/{org}/suspension"),
        Some(&admin),
        Some(json!({ "suspended": true, "reason": "Fraud checks" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (_, body) = call(
        &app,
        Method::GET,
        &format!("/v1/admin/projects?organization_id={org}"),
        Some(&admin),
        None,
    )
    .await;
    assert!(body["data"].is_array(), "{body}");

    // Now the account closes: signed out, anonymised, email free again.
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/me/close",
        Some(&owner),
        Some(close_me),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, _) = call(&app, Method::GET, "/v1/me", Some(&owner), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (name, closed): (String, bool) = sqlx::query_as(
        "SELECT full_name, closed_at IS NOT NULL FROM users WHERE email LIKE 'closed-%'",
    )
    .fetch_one(&pool)
    .await
    .expect("user");
    assert_eq!((name.as_str(), closed), ("Closed account", true));
    assert_eq!(outbox_count(&pool, "identity.account.closed").await, 1);
    register(&app, "closer@example.com").await;
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn maintenance_cleans_up_expired_links_and_old_events(pool: PgPool) {
    let app = app(pool.clone());
    let token = register(&app, "tidy@example.com").await;
    let (status, body) = call(
        &app,
        Method::POST,
        "/v1/me/email-change",
        Some(&token),
        Some(json!({ "new_email": "tidy-new@example.com", "password": "correct horse battery staple" })),
    )
    .await;
    assert!(status.is_success(), "{status} {body}");
    sqlx::query("UPDATE email_changes SET old_token_hash = '\\x01', new_token_hash = '\\x02'")
        .execute(&pool)
        .await
        .expect("hashes");

    // Still in time: nothing changes.
    let purge = kivanta_identity::email_change::purge_expired(&pool)
        .await
        .expect("purge");
    assert_eq!(purge, Default::default());

    // Past its 24 hours: cancelled, links dropped.
    sqlx::query("UPDATE email_changes SET expires_at = now() - interval '1 minute'")
        .execute(&pool)
        .await
        .expect("age");
    let purge = kivanta_identity::email_change::purge_expired(&pool)
        .await
        .expect("purge");
    assert_eq!(purge.expired, 1);
    let (status, hashes): (String, bool) = sqlx::query_as(
        "SELECT status, old_token_hash IS NULL AND new_token_hash IS NULL FROM email_changes",
    )
    .fetch_one(&pool)
    .await
    .expect("row");
    assert_eq!((status.as_str(), hashes), ("cancelled", true));
    let (_, body) = call(&app, Method::GET, "/v1/me/email-change", Some(&token), None).await;
    assert!(body["data"].is_null(), "{body}");

    // After 90 days the history goes.
    sqlx::query("UPDATE email_changes SET finished_at = now() - interval '91 days'")
        .execute(&pool)
        .await
        .expect("age");
    let purge = kivanta_identity::email_change::purge_expired(&pool)
        .await
        .expect("purge");
    assert_eq!(purge.deleted, 1);

    // Delivered outbox events go after 30 days; recent ones stay.
    let total = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM outbox_events")
            .fetch_one(&pool)
            .await
            .expect("count")
    };
    let before = total(pool.clone()).await;
    assert!(before > 0);
    sqlx::query(
        "UPDATE outbox_events SET status = 'completed', processed_at = now() - interval '31 days'
          WHERE id = (SELECT id FROM outbox_events ORDER BY created_at LIMIT 1)",
    )
    .execute(&pool)
    .await
    .expect("age");
    assert_eq!(
        kivanta_outbox::purge_processed(&pool).await.expect("purge"),
        1
    );
    assert_eq!(total(pool.clone()).await, before - 1);

    // Expired invitation links are dropped; the invitation row stays.
    let (owner, org) = business(&app, "inviter@example.com", "Invite Shop").await;
    let (status, body) = call(
        &app,
        Method::POST,
        &format!("/v1/organizations/{org}/invitations"),
        Some(&owner),
        Some(json!({ "email": "guest@example.com", "role": "org_viewer" })),
    )
    .await;
    assert!(status.is_success(), "{status} {body}");
    sqlx::query("UPDATE organization_invitations SET token_hash = decode(repeat('ab', 32), 'hex')")
        .execute(&pool)
        .await
        .expect("hash");
    assert_eq!(
        kivanta_organizations::invitations::clear_stale_tokens(&pool)
            .await
            .expect("clear"),
        0
    );
    sqlx::query("UPDATE organization_invitations SET expires_at = now() - interval '2 days'")
        .execute(&pool)
        .await
        .expect("age");
    assert_eq!(
        kivanta_organizations::invitations::clear_stale_tokens(&pool)
            .await
            .expect("clear"),
        1
    );
}

#[sqlx::test(migrator = "kivanta_database::MIGRATOR")]
async fn control_lists_search_filter_and_page(pool: PgPool) {
    let app = app(pool.clone());
    let admin = staff(&app, &pool, "pager@kivanta.test", "platform_support").await;
    for (email, name) in [
        ("one@example.com", "Mango Traders"),
        ("two@example.com", "Banana 50% Shop"),
        ("three@example.com", "Mango Juice Bar"),
    ] {
        business(&app, email, name).await;
    }
    let get = |uri: String| {
        let app = app.clone();
        let admin = admin.clone();
        async move {
            let (status, body) = call(&app, Method::GET, &uri, Some(&admin), None).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            body["data"].as_array().expect("list").clone()
        }
    };
    let names = |rows: &[Value]| -> Vec<String> {
        rows.iter()
            .map(|r| r["organization"]["name"].as_str().expect("name").to_owned())
            .collect()
    };

    // Search by name (wildcards are literal) or an owner's email.
    let rows = get("/v1/admin/organizations?search=mango".into()).await;
    assert_eq!(names(&rows), ["Mango Juice Bar", "Mango Traders"]);
    let rows = get("/v1/admin/organizations?search=50%25".into()).await;
    assert_eq!(names(&rows), ["Banana 50% Shop"]);
    let rows = get("/v1/admin/organizations?search=TWO@example.com".into()).await;
    assert_eq!(names(&rows), ["Banana 50% Shop"]);
    let rows = get("/v1/admin/organizations?status=suspended".into()).await;
    assert!(rows.is_empty());
    let rows = get("/v1/admin/organizations?kind=developer".into()).await;
    assert!(rows.is_empty());

    // Paging: two per page, then the rest from the last row's created_at.
    let first = get("/v1/admin/organizations?limit=2".into()).await;
    assert_eq!(first.len(), 2);
    let before = first[1]["organization"]["created_at"]
        .as_str()
        .expect("created_at");
    let rest = get(format!(
        "/v1/admin/organizations?limit=2&before={}",
        before.replace('+', "%2B")
    ))
    .await;
    assert_eq!(names(&rest), ["Mango Traders"]);

    // Users: search and status.
    let (status, body) = call(
        &app,
        Method::GET,
        "/v1/admin/users?search=three@",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"][0]["email"], "three@example.com");
    assert_eq!(body["data"].as_array().expect("list").len(), 1);
    let (_, body) = call(
        &app,
        Method::GET,
        "/v1/admin/users?status=suspended",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(body["data"], json!([]));
}
