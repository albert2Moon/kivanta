# Kivanta roadmap and current stage

**Read this first.** It says which stage the project is in, what is done, and
what to work on next. Update it in the same commit as any milestone.

_Last updated: 2026-12-22._

## Current stage

**Stage 5 (payments): done for MTN and Africa's Talking, including Control Billing and Risk.** Airtel Money: adapter built (2026-12-19) and tested against a local fake; the real-sandbox run waits for the Airtel keys in `.env`. Airtel payouts and reconciliation built (2026-12-19). Remaining: the real Airtel sandbox run and live provider credentials.
Stage 4 is done in the repository; the first production server is not set up yet.

Work goes **one workspace at a time**: finish one before touching the next.
Do not start payment features (Stage 5) until a provider sandbox is available.

| Stage | Scope | Status |
|---|---|---|
| 0 | Infrastructure foundation | Done |
| 1 | Control (super admin) workspace: admin tools | Done |
| 2 | Business workspace: everything that doesn't need payments | Done |
| 3 | Developer workspace: everything that doesn't need payments | Done |
| 4 | Small gaps and production readiness | Done (server setup pending) |
| 5 | Payments (MTN MoMo, then Airtel Money) and everything built on them | **In progress** (MTN done; Airtel adapter built) |

## Rules that apply at every stage

- Follow [`CLAUDE.md`](../CLAUDE.md) and the [design system](design/kivanta-design-system.md).
- Branches: only `main` and `dev`. Commit to `dev`; never create other branches.
- The Rust API is the only authority for business rules and access; the web app never decides access.
- No fake data and no fake payment success. Anything not built is shown as **Coming soon** (`status: "planned"` in `apps/web/lib/navigation.ts`).
- Money is integer minor units. Kivanta holds collected payments for 24-48 hours and pays them out (decided 2026-12-21); every movement goes through the double-entry ledger. No spendable wallets or transfers between users.
- Run `./scripts/check.sh` before committing.
- When a milestone lands, update this file, the README status line and the relevant docs in `docs/`.

## Done

### Stage 0: foundation (`106dca8` to `3112fb1`)

- Monorepo: Rust API (Axum, SQLx, Utoipa), Rust worker, Next.js web app, Postgres, Docker Compose, CI.
- Rust crates: `core`, `config`, `database`, `observability`, `identity`, `access`, `organizations`, `projects`, `audit`, `outbox`, `payments` (state machine only), `providers` (adapter trait only), `webhooks` (signing only), `notifications` (email), `storage`.
- Accounts: register, log in and out, sessions, email confirmation, password reset (emails sent by the worker over SMTP; Mailpit locally).
- Onboarding for developer and business accounts.
- Organisations, roles and permissions, audit log, outbox with retries and failed jobs.
- Projects and API keys (`kv_test_` / `kv_live_`; live keys only work once Control enables live access).
- OpenAPI spec and the generated TypeScript client (`packages/api-client`).
- UI built on shadcn components and the design tokens (UI pass 2).

### Shared across workspaces (`4e99c74`, `2d1cb99`)

- Team: invitations by email, role changes, member removal.
- Verification: document upload (10 MB max), submission, reviewed by Kivanta staff; never approved automatically.

### Stage 1: Control workspace (`ef7b27a`)

- Overview, Organisations (detail and suspension), Verification review queue and decisions, Users (detail, suspension, sign out everywhere), Staff, Projects (live access on and off), Audit log (search and paging), System (failed jobs and retry).
- Still **Coming soon** (needs payments): Providers, Transactions, Webhooks, Notifications, Credits, Billing, Risk.

### Stage 2: Business workspace (`efe796d`)

- Home with a getting-started checklist.
- Settings: profile editing. Contact details can change any time; name, registration type and country lock while verification is pending or verified.
- Branches: add, edit, archive and restore. Active names are unique per business; branches are archived, never deleted.
- Verification and Team pages.
- Still **Coming soon** (needs payments): Request a payment, Transactions, Payment links, QR codes, Invoices, Notifications, SMS and email bundles, Reports.

### Stage 3: developer workspace

Scope confirmed with the owner on 2026-12-18.

- Overview checklist: create a project, create a test key, make a first request (done once a test key has been used), confirm email, verify.
- Projects: rename and describe (`PATCH /v1/projects/{id}`; the slug never changes), archive and restore (`POST /v1/projects/{id}/status`). Archived projects' keys stop authenticating and no new keys can be created; all audited.
- API keys: "Test" and "Live" labels, key prefixes explained, and step-by-step rotation guidance.
- Quick start page: authenticate with a test key and call `/v1/credentials/introspect`.
- Still **Coming soon** (needs payments): Webhooks, Transactions, Request logs, Notifications, Credits, Usage, Billing.
- **Public developer docs (2026-12-20).** `/v1/openapi.json` and `/docs` publish only the secret-key routes (`openapi::PUBLIC_PATHS`); the full spec comes from `kivanta-api openapi` for the web client and is never served. `/documentation` covers quick start, authentication, payments and statuses, webhooks with verification code (Node, Python, PHP), test mode, SMS and email, errors and rate limits.

### Stage 4: small gaps and production readiness

Small gaps, done 2026-12-18:

- Business Home: the team step is now "Invite your team", done once a second member exists or an invitation is pending.
- Audit log targets use readable names in British spelling ("Organisation", "API key"); remaining "organization" copy in onboarding, navigation and marketing pages fixed.
- API keys page: keys of an archived project read "Paused".
- `scripts/check.sh` runs one command per line, so any failing step stops it.

Production readiness, done 2026-12-18 (owner chose a single VPS with Docker, and any SMTP provider):

- `infrastructure/production/`: Compose stack with Caddy (automatic TLS, the only published ports), API, worker, web, Postgres, a migration job, log rotation.
- Secrets in one root-only env file outside the repository (`/etc/kivanta/kivanta.env`).
- Nightly database and document backups with retention; restore tested locally.
- `health-check.sh` for cron alerts, plus an external uptime monitor.
- Runbook: [deployment](../infrastructure/deployment/README.md), [monitoring](../infrastructure/monitoring/README.md).

Left for the owner on the server itself: buy the VPS and domains, choose the SMTP provider and set SPF/DKIM/DMARC, choose an off-site backup destination and an uptime monitor, and do a first restore drill.

## Now: Stage 5, payments

MTN MoMo sandbox access exists since 2026-12-18; Airtel staging access since 2026-12-19. In order:

1. Provider adapters for MTN MoMo and Airtel Money behind the existing `providers` trait, plus the payment state machine in `payments`.
   - **In progress (2026-12-18).** The owner has MTN sandbox access. The MTN adapter (request to pay, status query, token refresh, idempotent retries) is built and tested against a local fake of the API. Callbacks are unsigned, so they only trigger a status query. Verified against the real MTN sandbox on 2026-12-18 (`cargo test -p kivanta-providers --test mtn_sandbox -- --ignored`): request accepted, retry idempotent, status successful. The state machine already exists. Airtel waits for its own sandbox.
   - **Airtel Money adapter (2026-12-19).** Built from the Airtel Uganda portal docs (summarised in `docs/providers/airtel.md`): OAuth token (cached, refreshed on 401), USSD push collection (`/merchant/v2/payments/`) with Kivanta's reference as Airtel's transaction id, transaction enquiry (`TS` success, `TF`/`TE` failed, `TIP`/`TA` pending), optional message signing (AES-256-CBC body signature with an RSA-encrypted key), B2C disbursement with the RSA-encrypted wallet PIN and duplicate-id idempotency, KYC user enquiry (barred or unknown numbers refused) and balance. Callbacks (`/v1/provider-callbacks/airtel_money_ug`) only trigger an enquiry, like MTN's. Tested against a local fake of the API (`crates/providers/tests/airtel_mock.rs`); payments to Airtel numbers (070, 074, 075) route to it when `AIRTEL_CLIENT_ID`/`AIRTEL_CLIENT_SECRET` are set. Super admins enter Airtel credentials per environment in Control → Providers (2026-12-19): client id, client secret and payout PIN stored encrypted and never shown, message signing on or off, hosts fixed per environment; "Test" asks Airtel for a token. Not yet: the real-sandbox run (`cargo test -p kivanta-providers --test airtel_sandbox -- --ignored --nocapture`, waits for Airtel to approve the app), and payouts to Airtel numbers (payout numbers are MTN only).
   - **Payouts to Airtel numbers (2026-12-19).** A payout number can be MTN MoMo (076, 077, 078, 039) or Airtel Money (070, 074, 075); the network follows the prefix and checks the number and registered name. Each payout number, payout and refund records its network, and the worker sends through that network's adapter (Airtel: B2C transfer with the encrypted PIN), never another. Network fees are free in the sandbox; live Airtel payouts are refused until `airtel_payout_fee_tiers_live` is set in `config/settlement.json`, like MTN's. Payout emails and the Balance and Control pages name the network. A refund goes back over the network the payer used. Not yet: the real Airtel sandbox run.
   - **Airtel reconciliation (2026-12-19).** The daily run also asks Airtel about yesterday's Airtel collections and payouts (`airtel_collections_confirmed`, `airtel_payouts_confirmed`); these checks appear once Airtel is set up or has transactions, and are "not checked" (run retried) if Airtel has transactions but no adapter. The live funds check adds the Airtel Money balance to MTN's Collection and Disbursement balances. An environment with only Airtel set up is still reconciled. A mismatch on either network pauses that environment's payouts.
   - **Refund checks and staff alerts (2026-12-19).** Reconciliation also asks each network about yesterday's successful refunds (`refunds_confirmed`, `airtel_refunds_confirmed`, shown on days with refunds). Every active super admin is emailed ("Action needed: …", with a link to the Control page) when reconciliation pauses an environment's payouts (once per pause, not on reruns), and when a payout or refund goes to `review` after every retry. Alerts are outbox events written in the same transaction as the change (`kivanta_payments::alerts`), so none is lost or sent for a change that rolled back. Live alerts are also texted (2026-12-19) to super admins who set an alert phone in Control → Staff (Ugandan numbers only; changes audited with the last three digits only), through Kivanta's live Africa's Talking account, not any organisation's credits; test-mode alerts are email only. If Africa's Talking live is not set up, or a text fails, the worker logs an error and the email still goes. A day whose run is still `incomplete` 3 hours after its first attempt (a network unreachable or not set up) also alerts staff, once per day and environment, listing the checks that could not run; payouts stay unpaused and the run keeps retrying every 30 minutes (2026-12-19).
2. Payments API for developers, with webhook delivery and logs.
   - **Done (2026-12-19).** `POST/GET /v1/payments` with required idempotency keys; payments stay `pending` until the worker confirms the outcome with the provider's status API, then `succeeded`, `failed` or `expired` (expired ones are re-checked for 24 hours for late confirmations). Status history with evidence per change. Signed webhooks (`Kivanta-Signature`) with retries over two days and a delivery log; deliveries to private addresses are refused. Dashboard Transactions and Webhooks pages. Verified end to end against the MTN sandbox (`cargo test -p kivanta-api --test api payments_against_mtn_sandbox -- --ignored`).
   - **Request logs and Usage done (2026-12-20):** every request made with an API key is logged as metadata only (method, path, status, duration, key prefix, environment, request id; never headers or bodies) and kept 30 days. Developer Request logs page with project, environment, outcome and request-id filters; Usage page with daily requests, payments and messages. A browser check of every page in all three workspaces passed on 2026-12-20.
   - **Webhook security done (2026-12-20):** signing secrets are stored encrypted (AES-256-GCM; the key is `SECRETS_ENCRYPTION_KEY`, never in the database; older clear-text secrets are encrypted when the API starts). Developers can rotate a secret from the Webhooks page; the old one keeps signing alongside the new one for 0, 24 or 72 hours (two `v1` values in `Kivanta-Signature`), and every rotation is audited.
   - Not yet: live MTN credentials. Back up `SECRETS_ENCRYPTION_KEY` with the database: without it every endpoint must rotate its secret.
3. Business features: request a payment, transactions, payment links, QR codes per branch, invoices, reports.
   - **Done (2026-12-19):** request a payment from the dashboard; Transactions with branch and status filters and KPIs (collected today, 7-day success rate, awaiting approval); payment links (fixed or customer-entered amount) with a public checkout at `/pay/<slug>`; one open-amount QR code per branch. A business works in test mode (MTN sandbox) until verified, then live. Dashboard requests and link changes are audited.
   - **Done (2026-12-19):** invoices (numbered per business, line items, due date, own payment link and QR, WhatsApp share, void), marked paid in the same transaction as the provider-confirmed payment; reports with daily totals in Kampala time and a CSV export (payers masked, spreadsheet formulas defused).
4. Notifications, and SMS and email credit bundles.
   - **Done (2026-12-19):** SMS through Africa's Talking (built and tested against a local fake; the real-sandbox test, `cargo test -p kivanta-notifications --test africastalking_sandbox -- --ignored`, passes since 2026-12-18; Africa's Talking's firewall answers 403 to requests without a User-Agent, so the client sends one), email through the existing SMTP sender. Fixed bundles bought with MTN MoMo through the payment engine; credits are added in the same transaction in which the provider confirms the payment. Bundles and prices are kept in the database and edited by super admins in Control → Credits (audited, before and after); the starting prices are **placeholders**: set real ones before launch. Balances with a full ledger, kept apart for test and live; a debit never takes a balance below zero; a message the provider refuses is refunded. `POST /v1/messages` for developers; Notifications pages with a Submitted → Accepted → Delivered step trail; optional SMS receipts to payers. Test-mode email only goes to the organisation's own team.
   - Message templates: saved SMS and email text with {{placeholders}}, managed on the Notifications page and chosen in the send dialog (dashboard and API via `template_id` + `variables`).
   - Invoice reminders (2026-12-18): optional automatic reminders to customers 3 days before, on and 3 days after the due date (from 09:00 EAT, each once per invoice; SMS to the invoice's phone, else email; standard wording or a chosen template with `customer_name`, `invoice_number`, `amount`, `due_date`, `pay_link`, `business`), plus "Send reminder" on an open invoice (at most one an hour). Each uses credits; a reminder that can't go (no credits, no contact) is recorded with the reason. Control → Message templates lets staff edit or delete any organisation's template (audited).
   - Project credits (2026-12-18): developers set SMS or email credits aside for a project; its API messages then use only that pool (no fallback to the shared credits), refunds go back to the pool they came from, and closing the pool returns what is left. Every move is in the credit history and the audit log.
   - Kivanta templates and previews (2026-12-18): staff create default SMS and email templates in Control that every organisation can use (read only for them). Writing your own templates needs a plan with `custom_message_templates` (Growth and Scale in `config/billing-plans.json`); existing own templates stay usable and deletable on other plans. Every template, the send dialog, SMS receipts and invoice reminders show a server-rendered preview of exactly what the customer gets (example values fill missing placeholders).
   - Not yet: live Africa's Talking credentials and sender ID.
5. Control: providers, transactions, webhooks, notifications, credits, billing, risk.
   - **Done (2026-12-19):** Control pages for Providers (which connections are configured, never secrets; payment outcomes per provider over 24 hours), Transactions (every payment with filters, status history and an audited "Check now" that asks the provider again), Webhooks (delivery rates per endpoint, failed deliveries, audited "Send again" with the same event id), Notifications (delivery by channel and status, recent failures) and Credits (revenue, credits sold, used and outstanding, bundles and purchases). All figures are counted from stored records.
   - **Billing done (2026-12-20):** monthly plans (placeholder prices in `config/billing-plans.json`; set real ones before launch). Only verified organisations are invoiced: one invoice per calendar month in Kampala time, issued by the worker, due in 7 days; the first one covers only the days left in the month. Invoices are paid with MTN MoMo through the payment engine and marked paid only when MTN confirms; one payment attempt at a time per invoice. Billing pages for businesses and developers; Control Billing with totals, invoices and an audited void.
   - **Plan limits done (2026-12-20):** four plans in `config/billing-plans.json` (Starter free at 3%, Growth 49,000 at 2.75%, Scale 199,000 at 2.5%, Enterprise set by staff on Scale's base); limits, features and fees come only from that file plus per-organisation overrides (`kivanta_payments::plan_limits`). One error, `plan_limit_reached` (limit, current, max, `upgrade_to`), and the web offers an Upgrade button for it wherever it happens. Each payment keeps the fee rate it was created with (`payments.fee_basis_points`; older payments 1%). Kivanta payout fee by amount band; daily payout free on Growth and Scale, payouts on request from Growth, first 2 a day free on Scale. Holding period 48 hours, 24 once established (60 days live, UGX 10m settled, no open risk flag), fixable by staff. Upgrades apply at once with proration; downgrades from the 1st of next month and delete nothing. Included SMS credits granted monthly by the worker, used before bought ones, never rolled over. Billing page shows plan, fee, usage and upgrade/downgrade; Control → organisation has change plan, custom terms, add-ons (Growth: extra branch, team pack) and holding period, all audited. Annual prices are stored but not billed (billing is monthly). After a downgrade the oldest branches, projects and team members up to the new limit stay editable and newer ones are read-only (no edits, new API keys or role changes) until the organisation upgrades or archives some; archiving, removing, revoking keys and taking payments always work (2026-12-20). Public pricing page (`/pricing`) reads `GET /v1/public/pricing`, so prices live only in the config. After a downgrade, history beyond the new plan's window (reports, CSV range, request logs) is hidden, not deleted: report data is never removed, request logs are kept at the old plan's retention for 30 days (also when staff shorten it with custom terms), and the Billing page says until when an upgrade brings it all back.
   - **Risk done (2026-12-20):** the worker checks every 5 minutes for repeated failures from one number, prompt flooding, large live payments and volume spikes (starting thresholds in `config/risk-rules.json`; tune before launch). Each signal is raised once; flags never block payments. Control → Risk is a review queue where staff confirm or dismiss each flag with a note (audited).
   - **Provider credentials in Control done (2026-12-21):** super admins enter MTN MoMo and Africa's Talking credentials per environment on Control → Providers. Keys are stored encrypted (`SECRETS_ENCRYPTION_KEY`, which replaces `WEBHOOK_SECRETS_KEY`), never shown again, and API hosts are fixed per environment. Stored credentials replace the environment file's and reach the API and worker within 10 seconds, without a restart; removing them falls back to the environment file. "Test" asks the provider for a token or account data (no money moves, no message is sent). Every save and removal is audited with field names only.
   - **Overdue billing done (2026-12-21):** owners and admins get one email per stage for each unpaid invoice: issued, 3 days before the due date, the day after, and a final notice at 7 days overdue. At 14 days overdue the organisation goes on a billing hold: new live payments (API, dashboard, payment links) are refused with a clear message, while test mode, paying Kivanta invoices and buying bundles keep working. The hold lifts in the same transaction in which MTN confirms the invoice payment, or when staff void the invoice. Holds are audited and listed in Control → Billing; the Billing page explains the pause.
   - **Bundle prices in Control done (2026-12-18):** super admins add bundles, change credits and prices, and take bundles off sale (never deleted); new purchases use the new price, past purchases keep theirs. Every change is audited with the values before and after.
   - **Invoices paid after voiding done (2026-12-18):** a payment MTN confirms for an invoice already voided is collected as usual and the invoice shows "Paid after voiding". An owner keeps it (a normal payment) or refunds it: the payer gets the full amount back through MTN Disbursement (the refund id is MTN's reference), the business's share comes out of its held money (if not yet released) or available money, Kivanta's fee is returned, and MTN's transfer fee comes from the available balance. If MTN refuses, the money returns and the owner can decide again; after 5 unknown outcomes a refund goes to `review`. Ledger accounts `refunds_in_progress` and `refunded`; reconciliation counts refunds in progress as owed. Every decision and outcome is audited. Control → Payouts lists refunds (those under review first) with "Ask MTN again" and "Settle" (paid with MTN's transaction id, or not sent so the money returns to the business and the owner can decide again), audited under the staff member's name (2026-12-19). Not yet: live MTN credentials.

6. Settlement and payouts (decided with the owner on 2026-12-21). Kivanta collects into its own MTN account, holds each payment, then pays it out minus its fee. A payee is a business, or a developer project (one payout number each). Settings in `config/settlement.json`: fee 1% (owner's range 0.5–1%, review for sustainability), hold 48 h for a payee's first 30 days of collections then 24 h, minimum payout UGX 10,000, MTN's transfer fee deducted from each payout, payouts both scheduled and on request.
   - **Prerequisite for live money:** a Bank of Uganda payment service provider licence (National Payment Systems Act 2020) and a trust account, confirmed with a lawyer; MTN Disbursement product access, and how money moves from the Collection to the Disbursement account.
   - **Stages 1–2 done (2026-12-21):** append-only double-entry ledger (`ledger_entries`; the database refuses edits and unbalanced transfers) posted in the same transaction that confirms a payment; holding period and release by the worker every minute; Balance pages for businesses and developer projects (available, held, paid out, fees, per-payment breakdown). Payout numbers: MTN MoMo only, checked with MTN's account-holder API (active, registered name), owners only, first number immediate, changes wait 48 hours with an email to every owner and can be cancelled.
   - Done 2026-12-18, stage 3: MTN Disbursement adapter (`PayoutProvider`: transfer, transfer status, account balance), idempotent on Kivanta's reference, refusing to mix Collection and Disbursement keys; tested against a local fake of MTN and, on 2026-12-18, the real MTN sandbox (a UGX 10,000 transfer completed and a retry was not sent twice). Disbursement credentials are a separate provider ("MTN MoMo payouts") in Control, whose Test button reads the payout account balance. The real-sandbox test (`cargo test -p kivanta-providers --test mtn_sandbox -- --ignored`) waits for a Disbursement subscription key from momodeveloper.mtn.com, then `cargo run -p kivanta-providers --example mtn_sandbox_setup -- disbursement`.
   - Done 2026-12-18, stage 4: payouts. Daily at 09:00 EAT (`scheduled_payout_hour_eat`) every payee with at least UGX 10,000 available and a payout number gets one payout of its whole balance; owners can also ask for one from the Balance page. Creating a payout moves the money to `payee_in_payout` in the same transaction (one open payout per payee), the worker commits `submitted` before calling MTN, and only MTN's final status moves it to `payee_paid_out` or back to `payee_available`; a transfer MTN has no record of is re-sent with the same reference, then goes to staff (`review`) after 5 tries. Paused by a staff pause (`POST /v1/admin/organizations/{id}/payouts/pause`, UI in stage 6), a billing hold (live), or an open or confirmed risk flag. Owners are emailed when a payout is paid or refused. MTN's fee is 0 in the sandbox; live fee tiers (`mtn_payout_fee_tiers_live`) must come from Kivanta's MTN agreement, and live payouts are refused until they are set. Verified against the real MTN sandbox: a UGX 20,000 collection, UGX 200 fee, and a scheduled UGX 19,800 payout confirmed by MTN.
   - Done 2026-12-18, stage 5: daily reconciliation. After 02:00 EAT the worker checks the previous EAT day for each environment with MTN set up: every ledger transfer balances, no payee balance is negative, held / on-its-way / paid-out ledger totals equal the settlement items and payouts behind them, MTN reports every collection and payout Kivanta marked successful that day as successful, and (live only) MTN's Collection plus Disbursement balances cover what payees are owed. A failed check pauses every payout in that environment (`payout_environment_pauses`) until staff resume it; a check MTN could not answer leaves the run `incomplete` and it retries after 30 minutes without pausing. Control API: `GET /v1/admin/reconciliation`, `POST /v1/admin/reconciliation/{environment}/run` and `/resume` (screens in stage 6). First real run: sandbox, 17 Dec, matched.
   - Done 2026-12-18, stage 6: Control screens. **Payouts** (`/admin/payouts`): money held, available, on its way and paid out, and Kivanta's fees, per environment; payouts under review with "Ask MTN again" and "Settle" (paid with MTN's transaction id, or not sent so the money returns; a note is required and the decision is audited under the staff member's name and emailed to owners); paused organisations with Resume; all payouts filtered by status and environment. **Reconciliation** (`/admin/reconciliation`): daily runs with each check, "Reconcile now" per environment, and Resume after a mismatch. Organisation page: payouts card with recent payouts and Pause/Resume (reason shown to owners).
   - Settlement and payouts are complete in the sandbox. Before live money: the Bank of Uganda licence and trust account, MTN production access for Collection and Disbursement, and MTN's live payout fee tiers in `config/settlement.json`.

A payment is only marked successful when the provider confirms it.
