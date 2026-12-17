# Environment variables

Real values are never committed. `.env` files are git-ignored; `.env.example` files list every variable with safe local defaults. In production, use the hosting platform's secret store.

## API and worker (`/.env`)

| Variable | Used by | Default | Description |
|---|---|---|---|
| `APP_ENV` | both | `development` | `development`, `test`, `staging` or `production`. Production enables stricter checks and JSON logs |
| `DATABASE_URL` | both | — (required) | PostgreSQL connection string. Secret |
| `DATABASE_MAX_CONNECTIONS` | both | `10` | Pool size |
| `DATABASE_MIN_CONNECTIONS` | both | `1` | |
| `DATABASE_ACQUIRE_TIMEOUT_SECS` | both | `5` | |
| `LOG_FORMAT` | both | `pretty` (`json` in production) | |
| `RUST_LOG` | both | `info,kivanta=debug` | Tracing filter |
| `API_BIND_ADDR` | API | `0.0.0.0:4000` | |
| `CORS_ALLOWED_ORIGINS` | API | empty | Comma-separated explicit origins. `*` is rejected; production requires `https` |
| `SESSION_TTL_HOURS` | API | `168` | Session lifetime |
| `API_REQUEST_TIMEOUT_SECS` | API | `30` | |
| `API_TRUST_PROXY_HEADERS` | API | `false` | Trust `X-Forwarded-For`. Enable only behind the BFF or a trusted load balancer |
| `AUTH_RATE_LIMIT_PER_MINUTE` | API | `20` | Per IP and per email on login/register |
| `RUN_MIGRATIONS_ON_STARTUP` | API | `true` (`false` in production) | |
| `WORKER_ID` | worker | `worker-<pid>` | Identifies lease owner |
| `WORKER_POLL_INTERVAL_MS` | worker | `1000` | |
| `WORKER_BATCH_SIZE` | worker | `25` | |
| `WORKER_LEASE_SECS` | worker | `120` | After this, a claimed event can be reclaimed |
| `WORKER_HEALTH_ADDR` | worker | unset | e.g. `0.0.0.0:4001` to expose `/health` and `/ready` |
| `SESSION_RETENTION_DAYS` | worker | `30` | Expired/revoked sessions older than this are deleted |

Docker Compose overrides: `POSTGRES_PASSWORD`, `POSTGRES_PORT` (5433), `REDIS_PORT` (6380), `API_PORT`, `WEB_PORT`.

## Web (`apps/web/.env.local`)

| Variable | Exposure | Description |
|---|---|---|
| `KIVANTA_API_URL` | server only | Where Next.js reaches the API (`http://localhost:4000`) |
| `NEXT_PUBLIC_API_DOCS_URL` | public | Link to the API reference |

No secret is ever prefixed `NEXT_PUBLIC_`.

## Not yet used (reserved)

`REDIS_URL` (distributed rate limiting), provider credentials (`MTN_*`, `AIRTEL_*`), email/SMS provider keys. These will be added with their integrations and documented here.
