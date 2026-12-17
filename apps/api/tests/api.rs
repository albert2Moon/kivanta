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
    };
    build_router(AppState::new(pool, config))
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
    assert!(body["paths"]["/v1/me"].is_object());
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
