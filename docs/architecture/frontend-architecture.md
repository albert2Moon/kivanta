# Frontend architecture

`apps/web` is a Next.js 16 App Router application in TypeScript (strict), styled with Tailwind CSS v4 and the shared `@kivanta/ui` design system.

## Experiences and layouts

| Area | Routes | Layout | Access |
|---|---|---|---|
| Public site | `/`, `/about`, `/payments`, `/developers`, `/businesses`, `/notifications`, `/pricing`, `/documentation`, `/contact`, `/privacy`, `/terms` | `app/(marketing)/layout.tsx` | Public |
| Authentication | `/auth/login`, `/auth/register`, `/auth/forgot-password`, `/auth/reset-password`, `/auth/verify-email`, `/auth/verify-otp` | `app/auth/layout.tsx` | Public |
| Onboarding | `/onboarding`, `/onboarding/account-type`, `/onboarding/developer`, `/onboarding/business`, `/onboarding/organization`, `/onboarding/verification`, `/onboarding/complete` | `app/onboarding/layout.tsx` | Signed in |
| Developer dashboard | `/dashboard/developer/**` | `OrgDashboardLayout kind="developer"` | Member of a developer org |
| Business dashboard | `/dashboard/business/**` | `OrgDashboardLayout kind="business"` | Member of a business org |
| Admin | `/admin/**` | `app/admin/layout.tsx` | Platform role (else 404) |

## Data flow and security

- **No secrets in the browser.** The session token lives in the HttpOnly `kv_session` cookie, set by `/api/auth/login|register` route handlers that strip it from the response body.
- **Server Components** call the API directly with `serverApi()` (`lib/api/server.ts`), which reads the cookie server-side. `getSession()` loads `/v1/me` once per request (`React.cache`).
- **Client Components** use TanStack Query with `browserApi`, which targets the same-origin proxy `/api/proxy/v1/*`. The proxy forwards to the API with the bearer token, blocks `/v1/auth/*`, and rejects cross-origin mutations (Origin check + SameSite=Lax).
- **Authorization is never decided in the frontend.** `proxy.ts` (Next 16 middleware) only redirects visitors without a cookie. Layouts hide navigation using permissions computed by the API, but every request is re-authorized by the API; manipulating routes or cookies grants nothing.
- No Next.js route contains business or payment logic.

## Folders

```text
app/            routes only (thin)
components/     app-wide building blocks: layout shells, brand, charts, providers
features/       feature modules: auth, onboarding, organizations, projects
lib/            env, API clients, navigation registry, formatting, HTTP helpers
styles/         Tailwind entry + theme mapping
```

## API client

`@kivanta/api-client` wraps `openapi-fetch` with types generated from the Rust API's OpenAPI spec (`pnpm openapi:generate`). `unwrap()` returns `data` or throws `ApiRequestError { status, code, details }`. CI fails if the generated files drift from the API.

## Forms

React Hook Form + Zod for immediate feedback. Zod rules mirror the API's rules for UX only; server `details[]` errors are mapped back onto fields (`applyFieldErrors`).

## Honest placeholders

Navigation entries are declared once in `lib/navigation.ts` with `status: "available" | "planned"`. Planned pages render `PlannedFeature`, which states that nothing is simulated and lists what is planned. Metrics without data use `<Stat value={null} />` (renders "—" with a reason); charts render an empty state for empty series. A unit test asserts every navigation entry has a page.

## Design system

The binding reference is [`docs/design/kivanta-design-system.md`](../design/kivanta-design-system.md). Do not introduce colours, fonts, radii or shadows that are not defined there.

- Tokens: `apps/web/styles/globals.css` is Appendix A verbatim (plus one `@source` line so Tailwind scans `packages/ui`).
- Fonts: Plus Jakarta Sans (400/500/600) and Roboto Mono (code only), self-hosted via `next/font`.
- `components/kivanta/transaction-status-badge.tsx` (Appendix B) provides `TransactionStatusBadge` and `<Amount>`. Every amount and transaction status must use them.
- `@kivanta/ui` implements the shadcn-style primitives with the design system's rules: cards `rounded-xl` without shadow, buttons `rounded-md`, dialogs/popovers `rounded-lg` with shadow, KPI figures in one `StatRow` with dividers, badges neutral by default (`success`/`destructive` only for payment outcomes and blocking states, `test` only for test mode).
- Developer workspace is in test mode (no live payments exist yet): gold `test-band`, Test/Live indicator (Live disabled), and a "Test data" label beside page titles. Admin uses `theme-control` (graphite sidebar).
- Tables: `density="compact"` (44px) in developer/admin, `density="comfortable"` (52px) in business; numeric columns use `numeric`.
- `/design` (development only) shows tokens, type scale, buttons, inputs, all eight transaction statuses and `<Amount>` sizes.

Deviation: shadcn's CLI (`shadcn init`) was not run; equivalent components live in `packages/ui` (Base UI primitives for dialog/menu) so dashboards and the future checkout share one implementation.

Known mismatch to resolve: the design system's status vocabulary (`successful`, `processing`, `reversed`) differs from the payments domain (`succeeded`, `pending` …, no `reversed`). Map API statuses to badge statuses in one function when transactions ship.
