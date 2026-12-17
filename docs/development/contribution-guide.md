# Contribution guide

## Branches and commits

The repository has exactly two long-lived branches. Do not create others.

| Branch | Contains | Deploys to |
|---|---|---|
| `dev` | Work in progress; all day-to-day commits land here | Development / staging |
| `main` | Production code only | Production |

- Commit to `dev`. Promote to production by merging `dev` into `main` once `dev` is green and reviewed.
- Never commit directly to `main`; it only receives merges from `dev` (and hotfixes cherry-picked from `dev`).
- Conventional Commits: `feat(api): add webhook endpoints`, `fix(web): …`. Scopes: `api`, `worker`, `web`, `ui`, `db`, `infra`, `docs`.
- Keep commits focused and never commit secrets or `.env` files.

## Before pushing to `dev` or merging into `main`

```bash
./scripts/check.sh
```

This runs rustfmt, clippy (`-D warnings`), all Rust tests (including database integration tests), the OpenAPI drift check, Prettier, ESLint, TypeScript, Vitest and the Next.js build. CI runs the same plus Docker image builds.

## Rules that reviews enforce

1. Business rules live in Rust crates. The web app never decides authorization, and Next.js routes contain no business or payment logic.
2. Domain functions take `MembershipAccess` and never trust client-supplied organization ids.
3. New tenant-owned tables carry `organization_id` with foreign keys; add isolation tests.
4. Money is `i64` minor units, rendered only through `<Amount>`.
5. A payment becomes successful only through `payments::check_transition` with provider-verified evidence.
6. Do not log secrets, tokens or full phone numbers.
7. Changing an API route or schema? Run `pnpm openapi:generate` and commit the result.
8. UI follows [the design system](../design/kivanta-design-system.md). No new colours, fonts, radii or shadows.
9. Unbuilt features show honest placeholders; never mock data as if it were real.
10. Migrations are append-only (see [migration guidelines](../database/migration-guidelines.md)).
