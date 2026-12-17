# Monitoring

What exists today:

- Structured logs (JSON in production) with a `request_id` on every HTTP span; the same id is returned in `x-request-id`.
- `/health` (liveness) and `/ready` (database reachable and migrations current) on the API; `/health` and `/ready` on the worker.
- Outbox counts by status (`GET /v1/admin/system/outbox`, Admin, System). A growing `pending` or any `dead` events need attention.

Planned: metrics export (request rate/latency/errors, outbox lag, provider latency and success rates), alerting on dead events and readiness failures, and error tracking.
