# Kivanta design system: implementation brief

> **For Claude Code.** Save this file as `docs/design-system.md` and add this line to the repo's `CLAUDE.md`:
> `For any UI work, read and follow docs/design-system.md. Do not introduce colours, fonts, radii or shadows that are not defined there.`

## 1. Context

Kivanta is a Uganda-first payment and business-communication infrastructure platform. It unifies MTN Mobile Money and Airtel Money collections behind one API, and adds payment links, QR codes, invoices, hosted checkout, and email/SMS notifications.

Kivanta **holds collected payments for 24-48 hours and pays them out** to each payee's MTN MoMo number (decided 2026-12-21). The only balance UI is the **Balance** page (available, held, paid out, fees, each backed by ledger records); never design a spendable "wallet", top-ups or transfers between users. Elsewhere, headline figures are things like *collected today*, *success rate* and *awaiting approval*.

Stack: Next.js (App Router) + TypeScript, Tailwind CSS v4, shadcn/ui, lucide-react icons. Backend is Rust; the frontend consumes a REST API.

### Surfaces and their density

| Surface | Users | Density |
|---|---|---|
| Marketing site | Prospects | Comfortable, `text-body` |
| Business dashboard | Merchants, accountants (often non-technical) | Comfortable, 52px table rows |
| Developer workspace | Engineers | Compact, 44px table rows |
| Kivanta Control (super-admin) | Internal ops | Compact, add `theme-control` to its layout |
| Hosted checkout | Merchants' customers, often on low-end Android | Mobile-first, minimal, fast |

## 2. Design direction

**Quiet confidence.** Premium, modern and elegant, without exaggeration. Very little colour, precise type, real data, and one signature element done well. If a choice looks like a generic Dribbble dashboard, it is wrong for Kivanta.

The signature element is **the money figure**: large amounts set in `text-display` with tabular numerals, and the currency code small and grey beside them. Everything else stays disciplined.

## 3. Setup task (do this first)

1. If not already done, initialise shadcn/ui for Next.js with Tailwind v4: `npx shadcn@latest init`. Install `tw-animate-css`, `lucide-react` and `next-themes`.
2. Replace `app/globals.css` with **Appendix A** exactly. Do not edit token values.
3. Replace `app/layout.tsx` with **Appendix C**, then wrap `children` in a `next-themes` `ThemeProvider` (`attribute="class"`, `defaultTheme="system"`, `enableSystem`).
4. Create `components/kivanta/transaction-status-badge.tsx` from **Appendix B**.
5. Adjust these shadcn components after adding them:
   - `card.tsx`: remove `shadow-sm`. Cards use `rounded-xl border bg-card`, no shadow.
   - `button.tsx`: keep `rounded-md`. Default variant is `primary` (Nile). Only one primary button per view; others use `outline`, `secondary` or `ghost`.
   - `badge.tsx`: fine for tags and counts. **Never use it for transaction status**; use `TransactionStatusBadge`.
   - `table.tsx`: header row `bg-muted/50 text-muted-foreground text-caption font-medium`, body rows `h-11` (compact) or `h-13` (comfortable), right-align numeric columns.
6. Build a `/design` route (dev only) showing: the colour tokens in light and dark, the type scale, buttons, inputs, a table with all 8 transaction statuses, `<Amount>` at every size, and the test-mode band. Use it to verify everything below.

## 4. Tokens

All tokens are defined in Appendix A. Use the semantic Tailwind classes (`bg-primary`, `text-muted-foreground`, `border-border`). Use raw scales (`nile-*`, `graphite-*`) only when no semantic token fits. **Never hard-code hex values in components.**

### Colour: six colours, one job each

| Token | Light | Its only job |
|---|---|---|
| `primary` (Nile) | `#0F5F57` | Primary buttons, focus rings, selected nav, links |
| `foreground` (Graphite) | `#1B1F1E` | Text; dark sidebar in Control |
| `background` (Mist) | `#F4F6F5` | Page canvas (cool neutral, never cream) |
| `card` (Paper) | `#FFFFFF` | Surfaces where work happens |
| `success` / `destructive` | `#187A42` / `#C2362B` | Successful / failed payments and blocking errors. Nothing else. |
| `test` (Gold) | `#C9962E` | Test mode only. Gold always means "not real money". |

- There is no warning, info, orange, blue or purple token, on purpose. Non-payment warnings (low SMS credits, pending verification) use a neutral `Alert` with an icon. Use `destructive` only when something is actually blocked.
- MTN yellow and Airtel red (`provider-mtn`, `provider-airtel`) appear **only** inside their official logo tiles, never in Kivanta's own UI.
- Charts: `chart-1` (Nile) for the current period, `chart-2` (graphite) for comparison. Solid lines, no gradient area fills, no 3D, no donut charts with more than 4 segments.

### Typography

Plus Jakarta Sans for everything; Roboto Mono only for code, API keys, endpoints, IDs and JSON.

| Class | Size / line height | Weight | Use |
|---|---|--- |---|
| `text-display` | 36 / 40, −2% tracking | 600 | KPI and hero amounts |
| `text-title` | 24 / 32, −1.5% | 600 | Page titles |
| `text-heading` | 18 / 26, −1% | 600 | Section and card titles |
| `text-body` | 16 / 26 | 400 | Marketing and long text |
| `text-ui` | 14 / 20 | 400 (500 for emphasis) | Dashboard default, tables, forms |
| `text-caption` | 12 / 16 | 400 | Meta, helper text, timestamps |
| `text-code` | 13 / 20 | 400, `font-mono` | Keys, endpoints, JSON |

- Weights 400, 500 and 600 only. Never 700 or bolder.
- Sentence case everywhere. **No uppercase labels or eyebrows**, no letter-spaced small caps.
- Keep marketing line length under ~70 characters (`max-w-prose` or narrower).

### Radius

`rounded-sm` 4px checkboxes · `rounded-md` 6px buttons, inputs, badges · `rounded-lg` 8px popovers, dialogs · `rounded-xl` 10px cards, panels · `rounded-2xl` 16px marketing sections only · `rounded-full` avatars and status dots only. Never pill-shaped buttons.

### Elevation and spacing

- No shadows except popovers, dropdowns, dialogs and toasts. Layering comes from Mist canvas vs white surface plus 1px `border`.
- 4px spacing grid. Page padding `px-6 lg:px-8`, section gaps `gap-6` or `gap-8`, card padding `p-5` or `p-6`.
- Summary figures (KPIs) sit in one row separated by vertical `border-l` dividers, **not** each in its own card.
- Do not chop every block into identical cards. Use cards for real objects (a payment link, a project, an invoice); use plain sections with headings for everything else.

## 5. Domain rules

### Money

- Always render amounts with `<Amount>` (Appendix B). Never format currency by hand.
- UGX has no decimals: `UGX 1,250,000`. Compact (`UGX 1.25M`) only in KPI tiles and chart axes.
- The currency code is separate from the figure, small and `text-muted-foreground`. Keep it a prop; more currencies come later.
- Every amount, count and percentage uses the `amount` utility (tabular numerals). Right-align numeric table columns.
- Reversed amounts are struck through (`<Amount reversed />`).

### Transaction status

- Always use `TransactionStatusBadge`: a dot or icon plus a word, never a filled pill.
- Only `successful` (green dot) and `failed` (red dot) have colour. `pending` (clock) and `processing` (spinner) are graphite. `created`, `cancelled` and `expired` are a hollow ring, `reversed` a return icon; all four are muted.
- The API distinguishes *accepted* from *succeeded*. Never show "Successful" until the provider has confirmed it. The same applies to notifications: *Submitted → Accepted → Delivered* is shown as a step trail, not one badge.

### Phone numbers and providers

- Display Ugandan numbers as `+256 772 418 093`. Accept input with or without `+256`/leading `0`, normalise on blur.
- Show the network with the official MTN or Airtel logo in a small neutral tile (16–20px). Never recolour the logos or borrow their colours.

### Test mode (sandbox)

- When the active environment is test, render `<div className="test-band" />` at the very top of the app shell and the checkout, and a `Test data` label (`bg-test-soft text-test-soft-foreground border border-test-border rounded-md px-2 text-caption`) beside the page title.

- API keys show their environment in the prefix (`sk_test_…`, `sk_live_…`), masked in `font-mono` with a copy button.

- Gold is used for nothing else, anywhere.

## 6. Surface guidance

**Business dashboard.** Light sidebar (`sidebar` tokens) with an organisation switcher at the top. Default page: *Collections* with KPI row (Collected today, Success rate, Awaiting approval), then a transactions table with filters. Primary action: *Create payment link*.

**Developer workspace.** Same shell, compact density. Project switcher plus environment toggle (Test / Live) in the sidebar header. Code blocks use a dark surface even in light mode (`bg-graphite-900 text-graphite-100 font-mono text-code rounded-lg`). HTTP methods as small neutral `Badge`s with `font-mono`, not coloured.

**Kivanta Control.** Add `theme-control` to the admin layout root: graphite sidebar on the normal canvas, so staff always know they're in the privileged area. Compact density.

**Hosted checkout.** Single column, max width 420px, centered. Merchant name and amount (`<Amount size="display" />`) first, then phone number input, network detected automatically with its logo, then one full-width primary button: `Pay UGX 45,000`. After submitting, show a clear waiting state: "Approve the payment on your phone", the number it was sent to, a calm progress indicator and a resend/change number option. On confirmation, one considered transition to the success state with a receipt summary. This success transition is the **one** orchestrated motion in the product. Must work well on a small, slow Android phone: no heavy images, no layout shift.

**Marketing site.** The same tokens, more space. Hero leads with what Kivanta does in plain words and a real product fragment (a checkout or a collections table), not abstract 3D shapes, gradient blobs or stock photos. `rounded-2xl` sections allowed here only.

## 7. Copy

- Write what things do: "Create payment link", "Approve on your phone", "Copy key".
- Sentence case, no "→" on buttons, no exclamation marks, no "please", no "successfully".
- No filler: avoid "unlock", "seamless", "powerful", "supercharge".
- Errors say what happened and what to do: "MTN didn't respond. Try again in a minute."
- Empty states invite an action: "No payments yet. Create a payment link to start collecting."

## 8. Avoid (these make it look generic)

- Cream or beige backgrounds; any colour not in the token file.
- Gradient fills, glows, glassmorphism, decorative blobs, heavy shadows.
- Dark "hero" KPI cards, coloured icon-in-circle decorations, rainbow status pills.
- Uppercase eyebrow labels, middle-dot meta strings as decoration, `→` on CTAs.
- Fade-and-slide-up animations on every section, hover lifts on every card.
- A monospace font for anything that isn't code.

## 9. Acceptance checks

Before finishing any UI task, confirm:

- [ ] No hex values or arbitrary colours in components; only tokens.
- [ ] Every amount uses `<Amount>`; numeric columns are right-aligned.
- [ ] Every transaction status uses `TransactionStatusBadge`.
- [ ] At most one `primary` button per view.
- [ ] Light and dark mode both checked on the `/design` route.
- [ ] Test mode shows the gold band and "Test data" label; live mode shows neither.
- [ ] Keyboard focus is visible on every interactive element; `prefers-reduced-motion` respected.
- [ ] Checkout tested at 360px width.

---

## Appendix A: globals.css

Path: `app/globals.css`

```css
/* ==========================================================================
   Kivanta design tokens  ·  shadcn/ui + Tailwind CSS v4
   Palette: Nile, Graphite, Mist, Paper, Signal green/red, Test gold.
   Every colour has one job. Values are OKLCH; the hex beside each is for Figma.
   ========================================================================== */

@import "tailwindcss";
@import "tw-animate-css";

@custom-variant dark (&:is(.dark *));

@theme {
  /* Brand scale: Nile (primary actions, focus, selection, links) */
  --color-nile-50: oklch(0.971 0.011 182.9); /* #EEF8F6 */
  --color-nile-100: oklch(0.930 0.027 185.1); /* #D5EEEA */
  --color-nile-200: oklch(0.860 0.053 184.2); /* #ABDDD5 */
  --color-nile-300: oklch(0.770 0.078 184.2); /* #78C5BA */
  --color-nile-400: oklch(0.664 0.093 184.2); /* #45A69A */
  --color-nile-500: oklch(0.574 0.092 183.4); /* #258A7E */
  --color-nile-600: oklch(0.499 0.082 183.8); /* #167268 */
  --color-nile-700: oklch(0.439 0.073 184.5); /* #0F5F57 */
  --color-nile-800: oklch(0.377 0.061 185.2); /* #0E4C46 */
  --color-nile-900: oklch(0.331 0.051 187.1); /* #0D3E3A */
  --color-nile-950: oklch(0.237 0.036 185.8); /* #062421 */

  /* Neutral scale: Graphite (text, surfaces, borders). Cool, not cream. */
  --color-graphite-50: oklch(0.971 0.002 165.1); /* #F4F6F5 */
  --color-graphite-100: oklch(0.955 0.004 157.2); /* #EEF1EF */
  --color-graphite-200: oklch(0.924 0.005 165.0); /* #E3E7E5 */
  --color-graphite-300: oklch(0.886 0.008 164.9); /* #D5DBD8 */
  --color-graphite-400: oklch(0.710 0.012 176.2); /* #9AA4A1 */
  --color-graphite-500: oklch(0.550 0.012 174.0); /* #6B7471 */
  --color-graphite-600: oklch(0.494 0.012 173.9); /* #5B6461 */
  --color-graphite-700: oklch(0.421 0.015 177.3); /* #45504D */
  --color-graphite-800: oklch(0.314 0.010 176.6); /* #2C3331 */
  --color-graphite-900: oklch(0.235 0.006 179.1); /* #1B1F1E */
  --color-graphite-950: oklch(0.188 0.005 173.8); /* #111413 */

  /* MTN / Airtel: logo tiles only, never Kivanta's own UI. */
  --color-provider-mtn: oklch(0.863 0.176 89.8); /* #FFCB05 */
  --color-provider-airtel: oklch(0.577 0.237 29.2); /* #E40000 */

  /* Type scale: size / line height / tracking / weight.
     Use: text-display, text-title, text-heading, text-body, text-ui, text-caption, text-code */
  --text-display: 2.25rem;            /* 36px  KPI and hero amounts */
  --text-display--line-height: 2.5rem;
  --text-display--letter-spacing: -0.02em;
  --text-display--font-weight: 600;
  --text-title: 1.5rem;               /* 24px  page titles */
  --text-title--line-height: 2rem;
  --text-title--letter-spacing: -0.015em;
  --text-title--font-weight: 600;
  --text-heading: 1.125rem;           /* 18px  section and card titles */
  --text-heading--line-height: 1.625rem;
  --text-heading--letter-spacing: -0.01em;
  --text-heading--font-weight: 600;
  --text-body: 1rem;                  /* 16px  marketing and long-form text */
  --text-body--line-height: 1.625rem;
  --text-ui: 0.875rem;                /* 14px  dashboard default, tables, forms */
  --text-ui--line-height: 1.25rem;
  --text-caption: 0.75rem;            /* 12px  meta, helper text, timestamps */
  --text-caption--line-height: 1rem;
  --text-code: 0.8125rem;             /* 13px  keys, endpoints, JSON */
  --text-code--line-height: 1.25rem;
}

@theme inline {
  --font-sans: var(--font-jakarta), ui-sans-serif, system-ui, sans-serif;
  --font-mono: var(--font-roboto-mono), ui-monospace, monospace;

  --color-background: var(--background);
  --color-foreground: var(--foreground);
  --color-card: var(--card);
  --color-card-foreground: var(--card-foreground);
  --color-popover: var(--popover);
  --color-popover-foreground: var(--popover-foreground);
  --color-primary: var(--primary);
  --color-primary-foreground: var(--primary-foreground);
  --color-secondary: var(--secondary);
  --color-secondary-foreground: var(--secondary-foreground);
  --color-muted: var(--muted);
  --color-muted-foreground: var(--muted-foreground);
  --color-accent: var(--accent);
  --color-accent-foreground: var(--accent-foreground);
  --color-destructive: var(--destructive);
  --color-destructive-foreground: var(--destructive-foreground);
  --color-border: var(--border);
  --color-input: var(--input);
  --color-ring: var(--ring);
  --color-success: var(--success);
  --color-success-foreground: var(--success-foreground);
  --color-success-soft: var(--success-soft);
  --color-success-soft-foreground: var(--success-soft-foreground);
  --color-destructive-soft: var(--destructive-soft);
  --color-destructive-soft-foreground: var(--destructive-soft-foreground);
  --color-test: var(--test);
  --color-test-foreground: var(--test-foreground);
  --color-test-soft: var(--test-soft);
  --color-test-soft-foreground: var(--test-soft-foreground);
  --color-test-border: var(--test-border);
  --color-chart-1: var(--chart-1);
  --color-chart-2: var(--chart-2);
  --color-chart-3: var(--chart-3);
  --color-chart-4: var(--chart-4);
  --color-chart-5: var(--chart-5);
  --color-sidebar: var(--sidebar);
  --color-sidebar-foreground: var(--sidebar-foreground);
  --color-sidebar-primary: var(--sidebar-primary);
  --color-sidebar-primary-foreground: var(--sidebar-primary-foreground);
  --color-sidebar-accent: var(--sidebar-accent);
  --color-sidebar-accent-foreground: var(--sidebar-accent-foreground);
  --color-sidebar-border: var(--sidebar-border);
  --color-sidebar-ring: var(--sidebar-ring);

  /* Radius follows hierarchy, not one value everywhere.
     shadcn mapping: button/input/badge use md, popover/dialog lg, card xl. */
  --radius-sm: calc(var(--radius) - 4px);  /* 4px  checkboxes, tiny chips   */
  --radius-md: calc(var(--radius) - 2px);  /* 6px  buttons, inputs, badges  */
  --radius-lg: var(--radius);              /* 8px  popovers, dialogs        */
  --radius-xl: calc(var(--radius) + 2px);  /* 10px cards and panels         */
  --radius-2xl: calc(var(--radius) + 8px); /* 16px marketing sections only  */
}

:root {
  --radius: 0.5rem;
  --background: oklch(0.971 0.002 165.1); /* #F4F6F5 */
  --foreground: oklch(0.235 0.006 179.1); /* #1B1F1E */
  --card: oklch(1.000 0 0); /* #FFFFFF */
  --card-foreground: oklch(0.235 0.006 179.1); /* #1B1F1E */
  --popover: oklch(1.000 0 0); /* #FFFFFF */
  --popover-foreground: oklch(0.235 0.006 179.1); /* #1B1F1E */
  --primary: oklch(0.439 0.073 184.5); /* #0F5F57 */
  --primary-foreground: oklch(1.000 0 0); /* #FFFFFF */
  --secondary: oklch(0.955 0.004 157.2); /* #EEF1EF */
  --secondary-foreground: oklch(0.235 0.006 179.1); /* #1B1F1E */
  --muted: oklch(0.955 0.004 157.2); /* #EEF1EF */
  --muted-foreground: oklch(0.494 0.012 173.9); /* #5B6461 */
  --accent: oklch(0.955 0.004 157.2); /* #EEF1EF */
  --accent-foreground: oklch(0.235 0.006 179.1); /* #1B1F1E */
  --destructive: oklch(0.544 0.179 28.9); /* #C2362B */
  --destructive-foreground: oklch(1.000 0 0); /* #FFFFFF */
  --border: oklch(0.924 0.005 165.0); /* #E3E7E5 */
  --input: oklch(0.886 0.008 164.9); /* #D5DBD8 */
  --ring: oklch(0.574 0.092 183.4); /* #258A7E */
  --success: oklch(0.512 0.123 152.6); /* #187A42 */
  --success-foreground: oklch(1.000 0 0); /* #FFFFFF */
  --success-soft: oklch(0.955 0.018 161.1); /* #E6F4EC */
  --success-soft-foreground: oklch(0.430 0.101 153.2); /* #135F34 */
  --destructive-soft: oklch(0.950 0.019 25.6); /* #FBEAE8 */
  --destructive-soft-foreground: oklch(0.452 0.145 28.9); /* #962A21 */
  --test: oklch(0.704 0.130 80.8); /* #C9962E */
  --test-foreground: oklch(0.257 0.044 81.9); /* #2E2107 */
  --test-soft: oklch(0.966 0.024 85.8); /* #FBF3E2 */
  --test-soft-foreground: oklch(0.452 0.087 81.5); /* #6E500E */
  --test-border: oklch(0.882 0.067 87.1); /* #EBD6A6 */
  --chart-1: oklch(0.439 0.073 184.5); /* #0F5F57 */
  --chart-2: oklch(0.710 0.012 176.2); /* #9AA4A1 */
  --chart-3: oklch(0.770 0.078 184.2); /* #78C5BA */
  --chart-4: oklch(0.886 0.008 164.9); /* #D5DBD8 */
  --chart-5: oklch(0.331 0.051 187.1); /* #0D3E3A */
  --sidebar: oklch(1.000 0 0); /* #FFFFFF */
  --sidebar-foreground: oklch(0.421 0.015 177.3); /* #45504D */
  --sidebar-primary: oklch(0.439 0.073 184.5); /* #0F5F57 */
  --sidebar-primary-foreground: oklch(1.000 0 0); /* #FFFFFF */
  --sidebar-accent: oklch(0.955 0.004 157.2); /* #EEF1EF */
  --sidebar-accent-foreground: oklch(0.235 0.006 179.1); /* #1B1F1E */
  --sidebar-border: oklch(0.924 0.005 165.0); /* #E3E7E5 */
  --sidebar-ring: oklch(0.574 0.092 183.4); /* #258A7E */
}

.dark {
  --background: oklch(0.177 0.007 178.8); /* #0E1211 */
  --foreground: oklch(0.939 0.005 165.0); /* #E8ECEA */
  --card: oklch(0.212 0.008 182.1); /* #151A19 */
  --card-foreground: oklch(0.939 0.005 165.0); /* #E8ECEA */
  --popover: oklch(0.237 0.009 184.4); /* #1A201F */
  --popover-foreground: oklch(0.939 0.005 165.0); /* #E8ECEA */
  --primary: oklch(0.664 0.093 184.2); /* #45A69A */
  --primary-foreground: oklch(0.237 0.036 185.8); /* #062421 */
  --secondary: oklch(0.254 0.009 184.5); /* #1E2423 */
  --secondary-foreground: oklch(0.939 0.005 165.0); /* #E8ECEA */
  --muted: oklch(0.254 0.009 184.5); /* #1E2423 */
  --muted-foreground: oklch(0.703 0.012 176.1); /* #98A29F */
  --accent: oklch(0.254 0.009 184.5); /* #1E2423 */
  --accent-foreground: oklch(0.939 0.005 165.0); /* #E8ECEA */
  --destructive: oklch(0.678 0.175 26.8); /* #F0645A */
  --destructive-foreground: oklch(0.196 0.057 27.7); /* #2A0806 */
  --border: oklch(0.282 0.010 176.4); /* #242B29 */
  --input: oklch(0.325 0.011 178.8); /* #2E3634 */
  --ring: oklch(0.664 0.093 184.2); /* #45A69A */
  --success: oklch(0.716 0.157 153.3); /* #3FBF73 */
  --success-foreground: oklch(0.220 0.050 153.1); /* #04210F */
  --success-soft: oklch(0.247 0.035 156.4); /* #12261A */
  --success-soft-foreground: oklch(0.835 0.100 158.0); /* #8FDDB0 */
  --destructive-soft: oklch(0.224 0.038 25.8); /* #2B1412 */
  --destructive-soft-foreground: oklch(0.806 0.095 25.0); /* #F7A8A1 */
  --test: oklch(0.772 0.121 84.1); /* #D9AE52 */
  --test-foreground: oklch(0.257 0.044 81.9); /* #2E2107 */
  --test-soft: oklch(0.254 0.030 81.1); /* #2A2111 */
  --test-soft-foreground: oklch(0.844 0.100 86.9); /* #E8C87E */
  --test-border: oklch(0.361 0.051 83.9); /* #4A3B1C */
  --chart-1: oklch(0.664 0.093 184.2); /* #45A69A */
  --chart-2: oklch(0.508 0.013 182.5); /* #5E6866 */
  --chart-3: oklch(0.860 0.053 184.2); /* #ABDDD5 */
  --chart-4: oklch(0.374 0.012 180.8); /* #3A4341 */
  --chart-5: oklch(0.499 0.082 183.8); /* #167268 */
  --sidebar: oklch(0.199 0.008 182.1); /* #121716 */
  --sidebar-foreground: oklch(0.852 0.008 177.3); /* #C9D0CE */
  --sidebar-primary: oklch(0.664 0.093 184.2); /* #45A69A */
  --sidebar-primary-foreground: oklch(0.237 0.036 185.8); /* #062421 */
  --sidebar-accent: oklch(0.254 0.009 184.5); /* #1E2423 */
  --sidebar-accent-foreground: oklch(0.939 0.005 165.0); /* #E8ECEA */
  --sidebar-border: oklch(0.282 0.010 176.4); /* #242B29 */
  --sidebar-ring: oklch(0.664 0.093 184.2); /* #45A69A */
}

/* Kivanta Control (super-admin): graphite sidebar so admins always know they
   are in the privileged environment. Add class="theme-control" to its layout. */
.theme-control {
  --sidebar: oklch(0.235 0.006 179.1); /* #1B1F1E */
  --sidebar-foreground: oklch(0.806 0.011 174.2); /* #B9C2BF */
  --sidebar-primary: oklch(0.664 0.093 184.2); /* #45A69A */
  --sidebar-primary-foreground: oklch(0.237 0.036 185.8); /* #062421 */
  --sidebar-accent: oklch(0.291 0.009 184.7); /* #272D2C */
  --sidebar-accent-foreground: oklch(1.000 0 0); /* #FFFFFF */
  --sidebar-border: oklch(0.314 0.010 176.6); /* #2C3331 */
  --sidebar-ring: oklch(0.664 0.093 184.2); /* #45A69A */
}

@layer base {
  * {
    @apply border-border outline-ring/50;
  }
  html {
    -webkit-font-smoothing: antialiased;
    -moz-osx-font-smoothing: grayscale;
    text-rendering: optimizeLegibility;
  }
  body {
    @apply bg-background text-foreground font-sans text-ui;
  }
  h1, h2, h3 {
    text-wrap: balance;
  }
}

/* Money. Figures align in columns; apply to every amount, count and percentage. */
@utility amount {
  font-variant-numeric: tabular-nums lining-nums;
  letter-spacing: -0.01em;
}

/* Test mode: hatched gold band across the top of the shell or checkout.
   Pair it with a "Test data" label; never use gold for anything else. */
@utility test-band {
  background-image: repeating-linear-gradient(135deg, var(--test) 0 8px, var(--test-border) 8px 16px);
  height: 3px;
}
```

## Appendix B: transaction-status-badge.tsx

Path: `components/kivanta/transaction-status-badge.tsx`

```tsx
// components/kivanta/transaction-status-badge.tsx
// Dot plus word, no filled pill. Only money that moved gets colour:
// successful is green, failed is red, everything else stays graphite.
import { Clock, Loader2, RotateCcw, type LucideIcon } from "lucide-react"
import { cn } from "@/lib/utils"

export type TransactionStatus =
  | "created" | "pending" | "processing" | "successful"
  | "failed" | "cancelled" | "expired" | "reversed"

type Marker =
  | { kind: "dot"; className: string }
  | { kind: "ring" }
  | { kind: "icon"; icon: LucideIcon; spin?: boolean }

const STATUS: Record<TransactionStatus, { label: string; marker: Marker; quiet?: boolean }> = {
  successful: { label: "Successful", marker: { kind: "dot", className: "bg-success" } },
  failed:     { label: "Failed",     marker: { kind: "dot", className: "bg-destructive" } },
  pending:    { label: "Pending",    marker: { kind: "icon", icon: Clock } },
  processing: { label: "Processing", marker: { kind: "icon", icon: Loader2, spin: true } },
  reversed:   { label: "Reversed",   marker: { kind: "icon", icon: RotateCcw }, quiet: true },
  created:    { label: "Created",    marker: { kind: "ring" }, quiet: true },
  cancelled:  { label: "Cancelled",  marker: { kind: "ring" }, quiet: true },
  expired:    { label: "Expired",    marker: { kind: "ring" }, quiet: true },
}

function StatusMarker({ marker }: { marker: Marker }) {
  if (marker.kind === "dot")
    return <span aria-hidden className={cn("size-[7px] shrink-0 rounded-full", marker.className)} />
  if (marker.kind === "ring")
    return <span aria-hidden className="size-[7px] shrink-0 rounded-full border-[1.5px] border-graphite-400" />
  const Icon = marker.icon
  return (
    <Icon
      aria-hidden
      strokeWidth={2.25}
      className={cn(
        "size-3.5 shrink-0 text-muted-foreground",
        marker.spin && "animate-spin [animation-duration:1.6s] motion-reduce:animate-none"
      )}
    />
  )
}

export function TransactionStatusBadge({
  status,
  className,
}: { status: TransactionStatus; className?: string }) {
  const { label, marker, quiet } = STATUS[status]
  return (
    <span
      className={cn(
        "inline-flex items-center gap-2 text-ui whitespace-nowrap",
        quiet ? "text-muted-foreground" : "text-foreground",
        className
      )}
    >
      <StatusMarker marker={marker} />
      {label}
    </span>
  )
}

// ---------------------------------------------------------------------------
// Money
// UGX has no minor unit, so no decimals. The currency code is kept separate
// from the figure so other currencies can be added later.

export function formatAmount(amount: number, { compact = false } = {}) {
  return new Intl.NumberFormat("en-UG", {
    maximumFractionDigits: compact ? 2 : 0,
    notation: compact ? "compact" : "standard",
  }).format(amount) // 1,250,000 or 1.25M
}

type AmountProps = {
  value: number
  currency?: string
  size?: "ui" | "heading" | "display"
  compact?: boolean
  reversed?: boolean
  className?: string
}

const SIZE = {
  ui:      { figure: "text-ui font-medium",  code: "text-caption" },
  heading: { figure: "text-heading",         code: "text-caption" },
  display: { figure: "text-display",         code: "text-ui font-normal tracking-normal" },
}

/** "UGX" small and grey, figure in tabular numerals. Reversed amounts are struck through. */
export function Amount({
  value, currency = "UGX", size = "ui", compact, reversed, className,
}: AmountProps) {
  const s = SIZE[size]
  return (
    <span
      className={cn(
        "amount inline-flex items-baseline gap-1.5 whitespace-nowrap",
        reversed && "text-muted-foreground line-through decoration-graphite-400",
        className
      )}
    >
      <span className={cn(s.code, "text-muted-foreground")}>{currency}</span>
      <span className={s.figure}>{formatAmount(value, { compact })}</span>
    </span>
  )
}
```

## Appendix C: layout.tsx

Path: `app/layout.tsx`

```tsx
// app/layout.tsx
// Loads Plus Jakarta Sans (400, 500, 600) and Roboto Mono through next/font,
// which self-hosts them: no request to Google at runtime, no layout shift.
import type { Metadata } from "next"
import { Plus_Jakarta_Sans, Roboto_Mono } from "next/font/google"
import "./globals.css"

const jakarta = Plus_Jakarta_Sans({
  subsets: ["latin"],
  weight: ["400", "500", "600"],
  variable: "--font-jakarta",
  display: "swap",
})

const robotoMono = Roboto_Mono({
  subsets: ["latin"],
  weight: ["400"],
  variable: "--font-roboto-mono",
  display: "swap",
})

export const metadata: Metadata = {
  title: "Kivanta",
  description: "Accept MTN and Airtel mobile money with one integration.",
}

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en" className={`${jakarta.variable} ${robotoMono.variable}`} suppressHydrationWarning>
      <body>{children}</body>
    </html>
  )
}
```
