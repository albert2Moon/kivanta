# Kivanta — notes for Claude Code

Before starting any work, read docs/roadmap.md to see the current stage and what to work on next. Stay within the current stage, and update the roadmap when a milestone lands.

For any UI work, read and follow docs/design/kivanta-design-system.md. Do not introduce colours, fonts, radii or shadows that are not defined there.

- Design tokens live only in `apps/web/styles/globals.css` (Appendix A of the design system, verbatim).
- Money is always rendered with `<Amount>`; transaction status with `TransactionStatusBadge` (`apps/web/components/kivanta/`).
- The Rust API is the only authority for business rules and authorization; the web app never decides access.
- Branches: only `main` (production) and `dev` (work in progress). Commit to `dev`; never create other branches; `main` only receives merges from `dev`.
- Run `./scripts/check.sh` before committing.
