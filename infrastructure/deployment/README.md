# Deployment

Kivanta runs in production on **one VPS with Docker Compose**
([`infrastructure/production/`](../production/)). Caddy terminates TLS and is
the only service with published ports; Postgres, the API, the worker and the web
app are reachable only on the internal Docker network.

| Service | Role |
|---|---|
| `caddy` | HTTPS for `WEB_DOMAIN` (web app) and `API_DOMAIN` (public API); certificates renewed automatically |
| `web` | Next.js dashboard; calls the API internally at `http://api:4000` |
| `api` | Rust API; does not migrate on startup |
| `worker` | Outbox jobs and email over SMTP |
| `postgres` | Database (volume `postgres-data`) |
| `backup` | Nightly `pg_dump` and uploaded documents to `BACKUP_DIR` |
| `migrate` | One-off migration job (profile `ops`) |

## Server requirements

- Ubuntu 24.04 LTS (or similar), 2 vCPU, 4 GB RAM, 40 GB disk to start. Building the Rust images needs the RAM; alternatively build images in CI and push them to a registry.
- Docker Engine with the Compose plugin.
- Firewall: allow 22 (SSH, keys only), 80 and 443. Nothing else.
- DNS: `A`/`AAAA` records for `WEB_DOMAIN` and `API_DOMAIN` pointing at the server, before the first start (Caddy needs them to get certificates).

## Secrets

All secrets live in one file outside the repository: `/etc/kivanta/kivanta.env`,
owned by root, mode `600`. Start from
[`kivanta.env.example`](../production/kivanta.env.example). It holds the
Postgres password and SMTP credentials. Keep a copy in the team's password
manager; it is not in the backups.

## Email

Any SMTP provider works (Postmark, Amazon SES, Resend, Mailgun ...). The worker
refuses to start in production without TLS (`starttls` or `tls`) and requires
https links. Before going live, set up SPF, DKIM and DMARC for the sender domain
in `EMAIL_FROM`, as the provider instructs.

## First deployment

```sh
sudo mkdir -p /etc/kivanta /var/backups/kivanta
sudo cp infrastructure/production/kivanta.env.example /etc/kivanta/kivanta.env
sudo chmod 600 /etc/kivanta/kivanta.env && sudoedit /etc/kivanta/kivanta.env

git clone <repo> /opt/kivanta && cd /opt/kivanta && git checkout main
alias kv='docker compose -f infrastructure/production/docker-compose.prod.yml --env-file /etc/kivanta/kivanta.env'
kv build
kv up -d postgres
kv run --rm migrate
kv up -d
kv run --rm api grant-platform-role <your email> <role>   # after registering, for the first staff account
```

## Releases

Only `main` is deployed.

```sh
cd /opt/kivanta && git pull --ff-only
kv build
kv run --rm migrate          # migrations must work with the running version
kv up -d                     # recreates changed services
```

Rollback: `git checkout <previous tag or commit>`, `kv build`, `kv up -d`.
Migrations are not rolled back automatically, which is why they must stay
backward compatible.

## Backups and restore

The `backup` container writes `kivanta-<time>.dump` (Postgres, custom format)
and `storage-<time>.tar.gz` (uploaded verification documents) to `BACKUP_DIR`
once at start-up and then daily at about 02:00 UTC, keeping
`BACKUP_RETENTION_DAYS` (default 14).

Backups on the same server don't survive losing the server. **Copy `BACKUP_DIR`
off the server daily**, for example with `rclone` or `restic` to object storage
in another region, from root's crontab.

Restore (test this before launch, then quarterly):

```sh
kv stop api worker web
kv exec -T postgres pg_restore -U kivanta -d kivanta --clean --if-exists --no-owner < /var/backups/kivanta/kivanta-<time>.dump
docker run --rm -v kivanta-prod_api-storage:/storage -v /var/backups/kivanta:/b:ro alpine \
  sh -c 'tar -xzf /b/storage-<time>.tar.gz -C /storage'
kv up -d
```

## Monitoring

See [monitoring](../monitoring/README.md).

## Limits of a single server

One API replica: the in-memory rate limiter is fine. Moving to several
replicas needs a load balancer and a Redis-backed rate limiter. Verification
documents are on a local volume; move them to object storage before running more
than one API server.
