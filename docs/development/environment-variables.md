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
| `STORAGE_DIR` | API | `var/storage` | Where uploaded verification documents are stored (local disk). Production should use encrypted object storage; see the storage crate |
| `RUN_MIGRATIONS_ON_STARTUP` | API | `true` (`false` in production) | |
| `WORKER_ID` | worker | `worker-<pid>` | Identifies lease owner |
| `WORKER_POLL_INTERVAL_MS` | worker | `1000` | |
| `WORKER_BATCH_SIZE` | worker | `25` | |
| `WORKER_LEASE_SECS` | worker | `120` | After this, a claimed event can be reclaimed |
| `WORKER_HEALTH_ADDR` | worker | unset | e.g. `0.0.0.0:4001` to expose `/health` and `/ready` |
| `SECRETS_ENCRYPTION_KEY` | api, worker | **required** | 32 random bytes, base64 (`openssl rand -base64 32`). Encrypts webhook signing secrets and provider credentials stored in the database. Back it up: without it every webhook endpoint must rotate its secret and provider credentials must be entered again |
| `SESSION_RETENTION_DAYS` | worker | `30` | Expired/revoked sessions older than this are deleted |
| `EMAIL_TRANSPORT` | worker | `log` | `smtp` delivers through an SMTP server; `log` logs a masked summary and sends nothing (refused in production) |
| `SMTP_HOST` | worker | — (required for smtp) | e.g. `localhost` for Mailpit, or your provider's SMTP host |
| `SMTP_PORT` | worker | `587` | `1025` for Mailpit, `587` (STARTTLS) or `465` (TLS) for providers |
| `SMTP_TLS` | worker | `starttls` | `none` (local only; refused in production), `starttls` or `tls` |
| `SMTP_USERNAME` / `SMTP_PASSWORD` | worker | unset | Provider credentials. Secret |
| `EMAIL_FROM` | worker | `Kivanta <no-reply@kivanta.localhost>` | Sender. Quote it in `.env` files because of the `<>` |
| `APP_BASE_URL` | worker | `http://localhost:3000` | Public web URL used in email links; must be https in production |

## MTN MoMo (payments)

| Variable | Used by | Default | Notes |
|---|---|---|---|
| `MTN_MOMO_SUBSCRIPTION_KEY` | api, worker | unset (adapter off) | Collection product key (`Ocp-Apim-Subscription-Key`). Secret |
| `MTN_MOMO_API_USER` / `MTN_MOMO_API_KEY` | api, worker | unset | Sandbox: created by `cargo run -p kivanta-providers --example mtn_sandbox_setup`. Live: issued by MTN. Secret |
| `MTN_MOMO_TARGET_ENVIRONMENT` | api, worker | `sandbox` | `sandbox`, or the live market such as `mtnuganda` |
| `AFRICASTALKING_USERNAME` | worker | unset (SMS off) | `sandbox` for the sandbox, else your Africa's Talking app username |
| `AFRICASTALKING_API_KEY` | worker | unset | API key of that app. Secret |
| `AFRICASTALKING_SENDER_ID` | worker | account default | Registered sender ID or short code (live only) |
| `AFRICASTALKING_BASE_URL` | worker | from username | Override for tests |
| `MTN_MOMO_BASE_URL` | api, worker | `https://sandbox.momodeveloper.mtn.com` | Live base URL comes from MTN |
| `MTN_MOMO_CALLBACK_URL` | api, worker | unset | Optional. Callbacks are unsigned and only trigger a status query |

## Airtel Money Uganda (payments)

See `docs/providers/airtel.md`. Calls only work from IPs on the Airtel app's Server IP Allowed List.

| Variable | Used by | Default | Notes |
|---|---|---|---|
| `AIRTEL_CLIENT_ID` / `AIRTEL_CLIENT_SECRET` | api, worker | unset (adapter off) | From developers.airtel.ug → app → Keys. Secret |
| `AIRTEL_BASE_URL` | api, worker | `https://openapiuat.airtel.ug` | `https://openapi.airtel.ug` for live |
| `AIRTEL_DISBURSEMENT_PIN` | api, worker | unset | Disbursement wallet PIN, sent RSA-encrypted. Needed only for transfers. Secret |
| `AIRTEL_MESSAGE_SIGNING` | api, worker | `false` | `true` only if message signing is on in the app's security settings |
| `AIRTEL_TEST_MSISDN` | tests | unset | Airtel number for the opt-in sandbox test |

Docker Compose overrides: `POSTGRES_PASSWORD`, `POSTGRES_PORT` (5433), `REDIS_PORT` (6380), `MAILPIT_SMTP_PORT` (1025), `MAILPIT_UI_PORT` (8025), `API_PORT`, `WEB_PORT`.

Email works with any provider that offers SMTP (Resend, Postmark, Amazon SES, Mailgun …); switching providers only changes these variables.

## Web (`apps/web/.env.local`)

| Variable | Exposure | Description |
|---|---|---|
| `KIVANTA_API_URL` | server only | Where Next.js reaches the API (`http://localhost:4000`) |
| `NEXT_PUBLIC_API_DOCS_URL` | public | Link to the API reference |

No secret is ever prefixed `NEXT_PUBLIC_`.

## Not yet used (reserved)

`REDIS_URL` (distributed rate limiting), payment provider credentials (`MTN_*`, `AIRTEL_*`), SMS provider keys. These will be added with their integrations and documented here.
