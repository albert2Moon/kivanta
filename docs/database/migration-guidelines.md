# Migration guidelines

Migrations live in `/migrations`, are plain SQL, and are applied by SQLx. They are **embedded into the API binary** at compile time (`crates/database`), so the deployed binary always carries the migrations it was tested with.

## Commands

```bash
cargo run -p kivanta-api -- migrate        # apply pending migrations
sqlx migrate add -r <name>                 # (optional) scaffold with sqlx-cli; we use forward-only files
```

`RUN_MIGRATIONS_ON_STARTUP=true` applies them when the API starts — convenient locally. In production, set it to `false` and run `kivanta-api migrate` as a release step before rolling out new API/worker versions.

## Rules

1. **Never edit a migration that has been applied anywhere shared** (staging/production). SQLx checksums applied files and will refuse to start. Add a new migration instead.
2. File names: `YYYYMMDDHHMMSS_description.sql`.
3. **Forward-only and backward-compatible.** The previous API version must keep working against the new schema during a rollout:
   - add nullable columns or columns with defaults; backfill; then add `NOT NULL` in a later migration;
   - never rename/drop a column in the same release that stops using it — expand, migrate, contract.
4. Create indexes on large tables with `CREATE INDEX CONCURRENTLY` in a migration containing only that statement (SQLx runs each file in a transaction unless it contains `-- no-transaction`).
5. Every tenant-owned table gets `organization_id`, a foreign key and an index. Prefer composite FKs to keep child rows inside their tenant.
6. Use `timestamptz`, `CHECK` constraints for enumerations, `bigint` minor units for money.
7. Seed data that the code depends on (roles, permissions) goes in migrations; when adding a permission, also add it to `crates/access` — the `seeded_permissions_match_rust_enums` test enforces this.

## Testing

`#[sqlx::test]` creates a fresh database per integration test and runs every migration, so `cargo test` validates the whole migration chain. CI additionally runs `migrate` twice against one database to prove idempotence.
