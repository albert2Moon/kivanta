# Deployment

## Order of operations for a release

1. Build images (CI): `kivanta-api`, `kivanta-worker` (Rust Dockerfile with `BIN`), and web (Vercel build or web Dockerfile).
2. Run migrations once: `kivanta-api migrate` (one-off job against the production database). Migrations must be backward compatible with the running version.
3. Roll out the API, then the worker.
4. Deploy the web app (Vercel) with `KIVANTA_API_URL` pointing at the API's internal or public URL.

## Production configuration checklist

- `APP_ENV=production`, `RUN_MIGRATIONS_ON_STARTUP=false`, `LOG_FORMAT=json`.
- `CORS_ALLOWED_ORIGINS` set to explicit https origins (the dashboard uses the BFF, so this is only needed for direct browser clients).
- `API_TRUST_PROXY_HEADERS=true` only if the API is reachable exclusively through a trusted proxy that sets `X-Forwarded-For`.
- `DATABASE_URL` with TLS (`sslmode=require`) from the secret store.
- Health checks: API `GET /ready`, worker `GET /ready` on `WORKER_HEALTH_ADDR`.
- At least 2 API replicas behind a load balancer. With more than one replica, add a Redis-backed rate limiter.
- Worker: 1+ replicas. Dead outbox events are visible in Admin, System.

## Not decided yet

Hosting provider for the Rust services (any container platform with long-running processes works), secret manager, and error tracking. These are recorded as open decisions in the infrastructure report.
