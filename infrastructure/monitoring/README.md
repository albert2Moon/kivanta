# Monitoring

## What exists

- Structured JSON logs with a `request_id` on every HTTP span; the same id is returned in `x-request-id`. Docker keeps 5 × 20 MB of logs per service: `kv logs -f api`.
- `/health` (liveness) and `/ready` (database reachable, migrations current) on the API and worker. Docker health checks restart nothing by themselves, but `restart: unless-stopped` brings crashed containers back.
- Outbox counts by status (Control, System). A growing `pending` count or any `dead` events need attention; dead jobs can be retried there.

## Alerts to set up on the production server

1. **External uptime monitor** (any hosted service) on `https://<API_DOMAIN>/ready` and `https://<WEB_DOMAIN>/`, every minute. This is the only check that notices the whole server being down.
2. **[`health-check.sh`](../production/health-check.sh)** from root's crontab every 5 minutes, with `MAILTO` set. It reports unhealthy or stopped containers, the public endpoints failing, no database backup in the last 26 hours, and a disk over 85% full.

   ```
   MAILTO=ops@example.com
   */5 * * * * /opt/kivanta/infrastructure/production/health-check.sh
   ```

## Planned

Metrics export (request rate, latency and errors; outbox lag; provider latency and success rates), alerts on dead outbox events, and error tracking.
