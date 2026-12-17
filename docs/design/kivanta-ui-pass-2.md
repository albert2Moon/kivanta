# Kivanta UI pass 2: shadcn throughout, dashboard shell, landing page

> **For Claude Code.** Follow `docs/design-system.md` for every token, colour, font and radius. This brief adds a second pass on top of it. Work on a new branch (`ui/pass-2`). Do the tasks in order and show the `/design` route plus screenshots of each changed page at 1440px and 390px when done.

## Task 0: Adopt shadcn components everywhere

Rule: **if shadcn/ui has a component for it, use it.** No hand-rolled cards, tables, badges, menus, tabs, dialogs or empty states. Add what's missing with `npx shadcn@latest add <name>`, then style only through tokens.

| Need | shadcn component |
|---|---|
| App shell, nav, org switcher | `sidebar` (with `SidebarProvider`, `SidebarInset`, `SidebarTrigger`, `collapsible="icon"`) |
| Page header path | `breadcrumb` |
| Tables | `table` + TanStack data-table pattern (sorting, filtering, pagination) |
| Empty states | `empty` |
| Checklists, settings rows, provider rows | `item` |
| Forms | `field`, `input`, `input-group`, `select`, `textarea`, `checkbox`, `switch`, `form` |
| Test/Live toggle | `toggle-group` (or `tabs` in the sidebar header) |
| Menus | `dropdown-menu`, `command` (for search / ⌘K later) |
| Overlays | `dialog`, `alert-dialog` (revoke key, delete), `sheet` (row details on mobile), `drawer` (checkout on mobile) |
| Feedback | `sonner` (toasts), `alert`, `spinner`, `skeleton` (loading) |
| Charts | `chart` (Recharts wrapper) |
| Misc | `badge`, `tooltip`, `avatar`, `separator`, `kbd`, `button-group`, `accordion`, `navigation-menu` (marketing nav) |

Some of these components (`empty`, `item`, `field`, `spinner`, `input-group`, `button-group`, `kbd`) are recent additions. If the installed shadcn version doesn't have one, update the CLI first; don't hand-roll it.

## Task 1: Install `dashboard-01` as the shell, then adapt it

```bash
git checkout -b ui/pass-2
npx shadcn@latest add dashboard-01
```

⚠️ `dashboard-01` writes its own `app/dashboard/page.tsx`, `app/dashboard/data.json` and components such as `app-sidebar.tsx`, `site-header.tsx`, `section-cards.tsx`, `chart-area-interactive.tsx`, `data-table.tsx`, `nav-*.tsx`. **Answer "no" to any overwrite prompt for files we already have**, or install it into a scratch app and copy the parts in. Our routes (`/dashboard/developer/*`, `/admin/*`) must keep working.

Keep from `dashboard-01`: the `SidebarProvider` / `SidebarInset` layout, `site-header` (sidebar trigger + title), `nav-user` in the sidebar footer, and the data-table structure.

Change from `dashboard-01` to match our system:

- `section-cards`: remove the gradient background (`bg-gradient-to-t from-primary/5…`) and `shadow-xs`. KPIs become one bordered panel with vertical `border-l` dividers between figures, values rendered with `<Amount>` or the `amount` utility. Trend badges: plain `text-caption`, green only for a real improvement in money collected, otherwise muted.
- `chart-area-interactive`: replace the gradient area with a single solid `chart-1` line, comparison period in `chart-2`, no fill.
- `data-table`: remove drag-and-drop rows (dnd-kit) and the drag handle column. Remove the demo tabs. Status column uses `TransactionStatusBadge`; the generic `active` status uses a dot + "Active" (sentence case), never a grey pill.
- Delete `data.json` demo content once real data is wired.

## Task 2: Fix the app shell (developer, business and Control)

1. **Use the full width.** The content is currently a ~1090px column centred in a 1620px area, leaving a large empty band on the left. Make the content left-aligned to the sidebar with `px-6 lg:px-8` and `max-w-[1400px]` (no `mx-auto` centring).
2. **The top bar is empty.** Use `site-header`: sidebar trigger, `breadcrumb` (Organisation / Section), and on the right the theme toggle and a help link. Same height as the sidebar header so the borders line up.
3. **Org switcher overflows** the sidebar's right edge by a few pixels. Rebuild it with the shadcn sidebar `team-switcher` pattern (`SidebarMenuButton` + `DropdownMenu`).
4. **Too many "Soon" items** (9 of 13 in developer, 10 of 13 in Control) make the product look empty. Show only built items in the nav. Put unbuilt ones in one collapsed `Coming soon` group at the bottom (`Collapsible` + `SidebarGroup`), muted, not clickable. Remove the "Soon" text labels next to each item.
5. **Getting started checklist:** don't strike through completed steps; strikethrough is reserved for reversed amounts. Use `item` rows: green check icon + muted text for done; empty circle + normal text + a button for the next step ("Create key"). Show progress as "2 of 5 done".
6. **New-organisation overview:** while there's no payment data, lead with the getting-started panel full width, and show the KPI row below it collapsed into one muted line ("Payment figures appear once collections are live"), instead of four boxes of dashes.
7. **Status values:** sentence case everywhere ("Active", "Sandbox only" as a neutral `badge variant="outline"`).
8. **Empty states:** rebuild with `empty` (icon, title, one line, one action). The API keys empty state should have a `Go to projects` button, not only text.
9. Admin header badge: keep "Admin" but use `badge variant="outline"` with sidebar tokens so it doesn't look like a white button.

## Task 3: Rewrite the landing page for business owners first

Today the page speaks only to developers: curl in the hero, "infrastructure", "normalised API", "HMAC-SHA256", "adapter interface", and a "Planned" badge on almost every feature. A shop owner can't tell what Kivanta does for them, and the badges make the product feel unfinished.

**Principle:** lead with what a business gets, in everyday words. Developers get one section on this page and their own `/developers` page with all the technical detail.

### New structure (use shadcn `navigation-menu`, `button`, `card`, `accordion`, `badge`, `item`)

1. **Nav:** Payments, Businesses, Developers, Pricing. Right side: Sign in, `Get early access` (primary).
2. **Hero**
   - Headline: **Get paid with MTN and Airtel mobile money**
   - Sub: *Send a payment link, show a QR code or share an invoice. Your customer pays from their phone, and you both get a confirmation by SMS.*
   - Buttons: `Get early access` (primary), `See how it works` (outline, scrolls to section 3).
   - One quiet line under the buttons: *Early access · Launching first in Uganda.* (single honest pre-launch note, replaces all per-feature "Planned" badges.)
   - **Visual (right side): a product image, not code.** A phone showing the Kivanta checkout ("Pay UGX 45,000 to Mama Nalongo's Shop", MTN selected), overlapping a small card of the SMS the merchant receives ("You received UGX 45,000 from 0772 418 093"). Build these as real React components rendered in a phone frame (so they're crisp and always on-brand), not stock images.
3. **How it works** (a real sequence, so numbered steps are fine): 1 *Create a payment link or invoice* · 2 *Your customer pays with mobile money* · 3 *You're notified and it shows in your dashboard.* Each step with a small UI fragment.
4. **What you can do** (cards with a UI image each): Payment links · QR codes for your counter · Invoices · Receipts and SMS alerts · Reports of every payment.
5. **Who it's for**, with real photography: shop and market traders, online sellers, schools and clinics collecting fees, service businesses. See image rules below.
6. **For developers** (the one technical section): *Building an app? Accept MTN and Airtel with one API.* Move the existing code panel here, plus three short points (test keys, signed webhooks, OpenAPI). Link: `Read the developer docs`.
7. **Trust, in plain words:** *Payments go to your business, not through a Kivanta wallet. Every payment has a record you can check.* (⚠️ Have this wording checked against the final settlement arrangement and legal advice before launch.)
8. **FAQ** (`accordion`): Do I need a developer? · How do I receive the money? · What does it cost? · Which networks work? · When can I start?
9. **Final call to action** + footer.

### Plain-language replacements (business-facing pages only)

| Instead of | Write |
|---|---|
| Payment and business communication infrastructure | Get paid by mobile money and keep customers updated |
| Collections | Payments you receive |
| Hosted checkout | A ready-made payment page |
| Webhooks / events | Instant payment alerts (developers page keeps "webhooks") |
| Notification credits | SMS and email bundles |
| Normalised API, adapters, provider integration | (developers page only) |
| Sandbox | Test mode |
| Organisation | Business (in business accounts) |

### Image rules

- **Product images:** build them as components in device or browser frames, using real-looking Ugandan data (names, UGX amounts, +256 numbers). They're always accurate and match the design system.
- **Photography:** real people in real Ugandan settings (a shop counter, a market stall, a boda rider, a salon). Ideally commission a local photographer; otherwise license from an Africa-focused stock library. Natural light, no staged "thumbs up at a laptop" shots. Store in `public/images/landing/`, serve with `next/image`, WebP/AVIF, explicit width/height, `priority` only on the hero.
- **No AI-generated people,** no 3D blobs, no gradient abstractions, no generic Western office stock.
- **MTN and Airtel logos:** use the official assets only, per each brand's guidelines and with permission, on neutral tiles.
- Leave clearly labelled placeholders (`<ImagePlaceholder label="Market trader at stall, landscape 3:2" />`) where photography isn't available yet, rather than inventing it.

### Developer page (`/developers`)

Move all technical content here: the curl/JSON hero, projects and environments, secret keys, OpenAPI, signed webhooks, request logs, sandbox. Developer jargon is correct here.

## Acceptance checks

- [ ] No hand-built equivalents of shadcn components remain (search for custom `Card`-like divs, tables, menus).
- [ ] Dashboards fill the available width; no centred narrow column.
- [ ] Nav shows only built features; unbuilt ones are in one collapsed group.
- [ ] No gradient KPI cards or gradient chart fills from `dashboard-01` remain.
- [ ] A non-technical reader can say what Kivanta does from the hero alone.
- [ ] No technical terms above the "For developers" section of the landing page.
- [ ] Hero image is a product visual, not code; all photos are real or clearly marked placeholders.
- [ ] Landing page checked at 390px; hero image stacks below the text.
- [ ] Lighthouse performance ≥ 90 on the landing page (images optimised, no layout shift).
