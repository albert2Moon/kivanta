# Frontend architecture

`apps/web` is a Next.js 16 App Router application in TypeScript (strict), styled with Tailwind CSS v4 and shadcn/ui components (Base UI primitives) that live in `apps/web/components/ui`.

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

## Design system and components

The binding references are [`docs/design/kivanta-design-system.md`](../design/kivanta-design-system.md) (tokens, type, colour rules) and [`docs/design/kivanta-ui-pass-2.md`](../design/kivanta-ui-pass-2.md) (shadcn everywhere, shell, landing page). Do not introduce colours, fonts, radii or shadows that are not defined there.

- **Tokens:** `apps/web/styles/globals.css` is Appendix A verbatim, plus `@import "shadcn/tailwind.css"` (state variants only, no tokens).
- **shadcn/ui:** initialised with `--base base` (Base UI). Components are added with `npx shadcn@latest add <name>` into `components/ui` and then adjusted to the design system:
  - text sizes use the token scale (`text-ui`, `text-caption`, …);
  - badges and controls use `rounded-md`, dialogs `rounded-lg` and cards `rounded-xl` with a border and no shadow;
  - shadows appear only on overlays.
  - Re-check these after adding or updating a component.
- **`cn` (`lib/utils.ts`)** configures tailwind-merge with the custom type scale. Without it, `text-ui` is mistaken for a colour and real colour classes are dropped. A test covers this.
- **Kivanta components (`components/kivanta`)** cover what shadcn has no equivalent for:
  - `Amount` and `TransactionStatusBadge` (Appendix B);
  - `KpiRow` and `KpiPending`;
  - `StatusText` (dot plus sentence-case word);
  - `TestBand` and `TestDataLabel`;
  - `PageHeader` and `ImagePlaceholder`;
  - `OptionSelect` (shadcn Select for option lists);
  - `DataTable` (the shadcn TanStack data-table pattern with sorting, filtering and pagination; 44px or 52px rows).
- **Shell (`components/layout/dashboard-shell.tsx`):** the dashboard-01 layout.
  - `SidebarProvider` and `SidebarInset`, with content left-aligned to max 1400px.
  - Sidebar header: team switcher. Footer: `nav-user`.
  - Site header: trigger, breadcrumb, theme toggle and help.
  - Developer workspace: Test/Live `toggle-group` and the gold test band.
  - Control: `theme-control`.
  - Navigation shows only built features. Unbuilt ones sit in one collapsed, non-clickable "Coming soon" group; their pages still exist and explain what is planned.
- **dashboard-01:** not installed as-is. Its demo route, `data.json`, drag-and-drop table and gradient cards/charts conflict with our routes and the design system. The layout, header, `nav-user` and data-table structure were rebuilt from it.
- **Charts** use shadcn `chart`: a solid `chart-1` line for the current period and `chart-2` for comparison, with no fills.
- **Landing page:** written for business owners first. Product visuals are components (`components/marketing/product-visuals.tsx`). Photography uses labelled `ImagePlaceholder`s until real photos are commissioned or licensed. Network tiles show names on neutral tiles until official MTN and Airtel logos are licensed. Technical content lives on `/developers`.
- **Checkout** (`components/checkout`): the four hosted-checkout states from the mockups (pay, approve on phone, received, didn't go through), presentational until collections exist. They appear on `/design` and inside the landing page's phone illustrations. Network tiles are slots for the licensed MTN/Airtel logos.
- **Mockup alignment:** where a mockup shows figures that don't exist yet (payments, request logs, provider health), the layout is kept and the figures are replaced by a single pending line, never sample data.
- **`/design`** (development only) shows tokens, type scale, buttons, form controls, statuses, amounts, KPI row, chart, empty and item states, and code.

Known mismatch to resolve: the design system's status vocabulary (`successful`, `processing`, `reversed`) differs from the payments domain (`succeeded`, `pending` …, no `reversed`). Map API statuses to badge statuses in one function when transactions ship.
