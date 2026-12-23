import { ClosingCta, CodeBlock, PageHero, container } from "@/components/marketing/blocks";
import { type DocSection, DocsSections } from "@/components/marketing/docs-sections";
import { pageMetadata } from "@/lib/metadata";
import { publicEnv } from "@/lib/public-env";
import { site } from "@/lib/site";

export const metadata = pageMetadata({
  title: "Documentation",
  description:
    "Connect your app to Kivanta: request MTN Mobile Money and Airtel Money payments, receive signed webhooks and send SMS and email from your server.",
  path: "/documentation",
});

const verifyNode = `import crypto from "node:crypto";

// Use the raw request body exactly as received, before any JSON parsing.
export function verifyKivanta(rawBody, header, secret, toleranceSeconds = 300) {
  const parts = header.split(",").map((p) => p.trim());
  const t = Number(parts.find((p) => p.startsWith("t="))?.slice(2));
  const signatures = parts.filter((p) => p.startsWith("v1=")).map((p) => p.slice(3));
  if (!t || signatures.length === 0) return false;
  if (Math.abs(Date.now() / 1000 - t) > toleranceSeconds) return false;

  const expected = crypto
    .createHmac("sha256", secret)
    .update(\`\${t}.\${rawBody}\`)
    .digest("hex");
  return signatures.some(
    (s) =>
      s.length === expected.length &&
      crypto.timingSafeEqual(Buffer.from(s), Buffer.from(expected)),
  );
}

// Express: keep the raw body for this route.
app.post("/kivanta/webhooks", express.raw({ type: "application/json" }), (req, res) => {
  const ok = verifyKivanta(
    req.body.toString("utf8"),
    req.get("Kivanta-Signature") ?? "",
    process.env.KIVANTA_WEBHOOK_SECRET,
  );
  if (!ok) return res.sendStatus(400);
  const event = JSON.parse(req.body);
  res.sendStatus(200); // answer quickly, then do the work
  handleEvent(event);
});`;

const verifyPython = `import hashlib, hmac, time

def verify_kivanta(raw_body: bytes, header: str, secret: str, tolerance: int = 300) -> bool:
    parts = [p.strip() for p in header.split(",")]
    t = next((p[2:] for p in parts if p.startswith("t=")), None)
    signatures = [p[3:] for p in parts if p.startswith("v1=")]
    if not t or not signatures or abs(time.time() - int(t)) > tolerance:
        return False
    expected = hmac.new(
        secret.encode(), f"{t}.".encode() + raw_body, hashlib.sha256
    ).hexdigest()
    return any(hmac.compare_digest(s, expected) for s in signatures)`;

const verifyPhp = `<?php
function verify_kivanta(string $rawBody, string $header, string $secret, int $tolerance = 300): bool {
    $t = null; $signatures = [];
    foreach (explode(",", $header) as $part) {
        [$k, $v] = array_pad(explode("=", trim($part), 2), 2, "");
        if ($k === "t") $t = (int) $v;
        if ($k === "v1") $signatures[] = $v;
    }
    if (!$t || !$signatures || abs(time() - $t) > $tolerance) return false;
    $expected = hash_hmac("sha256", $t . "." . $rawBody, $secret);
    foreach ($signatures as $s) {
        if (hash_equals($expected, $s)) return true;
    }
    return false;
}

$raw = file_get_contents("php://input");
if (!verify_kivanta($raw, $_SERVER["HTTP_KIVANTA_SIGNATURE"] ?? "", getenv("KIVANTA_WEBHOOK_SECRET"))) {
    http_response_code(400);
    exit;
}
$event = json_decode($raw, true);
http_response_code(200);`;

export default function DocumentationPage() {
  const sections: DocSection[] = [
    {
      id: "quick-start",
      label: "Quick start",
      content: (
        <>
          <ol className="mt-3 list-decimal pl-5 text-muted-foreground [&_li]:mt-1.5">
            <li>
              <a href="/auth/register">Create a developer account</a>, then a project.
            </li>
            <li>
              Create a test key in <strong>API keys</strong>. It starts with <code>kv_test_</code>{" "}
              and is shown once, so store it in your server&apos;s environment.
            </li>
            <li>Check the key:</li>
          </ol>
          <CodeBlock className="mt-3">{`curl $KIVANTA_API_URL/v1/credentials/introspect \\
  -H "Authorization: Bearer $KIVANTA_SECRET_KEY"`}</CodeBlock>
          <p>
            Set <code>KIVANTA_API_URL</code> to the API address from your dashboard&apos;s Quick
            start. A valid key returns its project and environment:
          </p>
          <CodeBlock className="mt-3">{`{
  "data": {
    "credential_id": "0193...",
    "project_id": "0193...",
    "environment": "sandbox",
    "scopes": []
  }
}`}</CodeBlock>
          <ol start={4} className="mt-3 list-decimal pl-5 text-muted-foreground [&_li]:mt-1.5">
            <li>
              <a href="#payments">Request a test payment</a>.
            </li>
            <li>
              Add a webhook endpoint in <strong>Webhooks</strong> and{" "}
              <a href="#verify">verify its signature</a>.
            </li>
            <li>
              When your app works in test mode, <a href="#test-mode">go live</a>.
            </li>
          </ol>
        </>
      ),
    },
    {
      id: "authentication",
      label: "Authentication",
      content: (
        <>
          <ul>
            <li>
              Send your project secret key as a bearer token:{" "}
              <code>Authorization: Bearer kv_test_...</code>.
            </li>
            <li>
              <code>kv_test_</code> keys work in test mode; <code>kv_live_</code> keys move real
              money and are only issued to verified organisations.
            </li>
            <li>
              Secret keys belong on your server. Never put them in a website, a mobile app or a
              public repository. If a key leaks, revoke it in the dashboard and create a new one.
            </li>
            <li>
              Payments and messages are separated by project and environment: a key only sees what
              was created with keys of the same project and environment.
            </li>
          </ul>
        </>
      ),
    },
    {
      id: "payments",
      label: "Request a payment",
      content: (
        <>
          <p>
            Send the amount, the customer&apos;s number and a short description. The customer gets
            an approval prompt on their phone and approves with their PIN.
          </p>
          <CodeBlock className="mt-3">{`curl -X POST $KIVANTA_API_URL/v1/payments \\
  -H "Authorization: Bearer $KIVANTA_SECRET_KEY" \\
  -H "Idempotency-Key: order-1042" \\
  -H "Content-Type: application/json" \\
  -d '{
    "amount_minor": 45000,
    "currency": "UGX",
    "phone": "+256772418093",
    "description": "Order 1042: school shoes"
  }'`}</CodeBlock>
          <ul>
            <li>
              <code>amount_minor</code>: a whole number. UGX has no minor unit, so{" "}
              <code>45000</code> is UGX 45,000. Up to UGX 10,000,000 per payment.
            </li>
            <li>
              <code>phone</code>: the payer&apos;s number, as <code>0772418093</code> or{" "}
              <code>+256772418093</code>.
            </li>
            <li>
              <code>provider</code> (optional): <code>mtn_momo_ug</code> or{" "}
              <code>airtel_money_ug</code>. Left out, it follows the number&apos;s network.
            </li>
            <li>
              <code>Idempotency-Key</code> (required): a value unique to this payment, such as your
              order ID. If a request times out, retry with the same key and body: you get the
              original payment back instead of charging twice. Use a new key for each new payment.
            </li>
          </ul>
          <p>The response is the payment, never already successful:</p>
          <CodeBlock className="mt-3">{`{
  "data": {
    "id": "0193...",
    "status": "pending",
    "amount": { "amount_minor": 45000, "currency": "UGX" },
    "payer": "256*******093",
    "description": "Order 1042: school shoes",
    "provider": "mtn_momo_ug",
    "environment": "sandbox",
    "provider_reference": null,
    "failure_reason": null,
    "expires_at": "2026-12-20T10:10:00Z",
    "completed_at": null,
    "created_at": "2026-12-20T10:00:00Z"
  }
}`}</CodeBlock>
          <p>
            Store the <code>id</code> with your order. Look a payment up with{" "}
            <code>GET /v1/payments/{"{id}"}</code>, or list recent ones with{" "}
            <code>GET /v1/payments</code>. Numbers are masked in responses.
          </p>
        </>
      ),
    },
    {
      id: "lifecycle",
      label: "Payment statuses",
      content: (
        <>
          <ul>
            <li>
              <code>pending</code>: waiting for the customer to approve. The prompt lasts 10
              minutes.
            </li>
            <li>
              <code>succeeded</code>: the network confirmed the payment and Kivanta verified it.{" "}
              <strong>Only this status means you were paid.</strong> Fulfil the order now.
            </li>
            <li>
              <code>failed</code>: declined, wrong PIN or not enough balance. See{" "}
              <code>failure_reason</code>.
            </li>
            <li>
              <code>expired</code>: not approved in time. If the network confirms late, within 24
              hours, it becomes <code>succeeded</code> and you get a webhook.
            </li>
            <li>
              <code>cancelled</code>: stopped before it completed.
            </li>
          </ul>
          <p>
            Kivanta never marks a payment successful from a provider callback alone; it always
            checks the outcome with the network first. Use webhooks to hear about outcomes, and{" "}
            <code>GET /v1/payments/{"{id}"}</code> as a backup.
          </p>
        </>
      ),
    },
    {
      id: "refunds",
      label: "Refunds",
      content: (
        <>
          <p>
            Refund all or part of a <code>succeeded</code> payment, more than once up to its amount.
            Send an <code>Idempotency-Key</code>; leave out <code>amount_minor</code> to refund
            everything not yet refunded.
          </p>
          <CodeBlock className="mt-3">{`POST /v1/payments/{id}/refunds
Authorization: Bearer kv_test_...
Idempotency-Key: refund-order-1042
Content-Type: application/json

{ "amount_minor": 15000, "reason": "One pair returned" }`}</CodeBlock>
          <ul>
            <li>
              The payer gets the amount back from your project&apos;s balance. The network&apos;s
              transfer fee is also taken from it, and Kivanta returns its fee on the refunded part.
            </li>
            <li>
              Refunds over UGX 500,000 start <code>awaiting_approval</code> until an owner or admin
              approves them in the dashboard.
            </li>
            <li>
              Statuses: <code>queued</code> and <code>submitted</code> (on the way),{" "}
              <code>succeeded</code>, <code>failed</code> (the money is back in your balance),{" "}
              <code>rejected</code> (not approved) and <code>review</code> (Kivanta is confirming it
              with the network).
            </li>
            <li>
              A refund fails with <code>409</code> if the payment isn&apos;t <code>succeeded</code>,
              is already refunded in full, or your available balance is too low.
            </li>
            <li>
              List a payment&apos;s refunds with <code>GET /v1/payments/{"{id}"}/refunds</code>.
            </li>
          </ul>
        </>
      ),
    },
    {
      id: "webhooks",
      label: "Webhooks",
      content: (
        <>
          <p>
            Add an HTTPS endpoint per project and environment in <strong>Webhooks</strong>. Kivanta
            sends a <code>POST</code> when a payment reaches an outcome:
          </p>
          <ul>
            <li>
              <code>payment.succeeded</code>, <code>payment.failed</code>,{" "}
              <code>payment.expired</code>, <code>payment.cancelled</code>
            </li>
            <li>
              <code>refund.succeeded</code>, <code>refund.failed</code> (also sent when a refund is
              rejected): <code>data</code> is the refund
            </li>
          </ul>
          <CodeBlock className="mt-3">{`POST /kivanta/webhooks
Content-Type: application/json
Kivanta-Signature: t=1766224800,v1=5f2b...

{
  "id": "0193...",
  "type": "payment.succeeded",
  "created_at": "2026-12-20T10:00:41Z",
  "data": { ...the payment, as returned by GET /v1/payments/{id} }
}`}</CodeBlock>
          <ul>
            <li>Answer with any 2xx within 10 seconds. Do slow work after answering.</li>
            <li>
              Failed deliveries are retried after 1 minute, 5 minutes, 30 minutes, 2 hours, 6 hours,
              12 hours and 24 hours, then marked failed. Every attempt is in your delivery log.
            </li>
            <li>
              The same event can arrive more than once. Use the event <code>id</code> to ignore
              repeats, and check the payment&apos;s <code>status</code> before fulfilling.
            </li>
            <li>Endpoints on private or local network addresses are refused.</li>
          </ul>
        </>
      ),
    },
    {
      id: "verify",
      label: "Verify a webhook",
      content: (
        <>
          <p>
            Every request carries{" "}
            <code>Kivanta-Signature: t=&lt;unix seconds&gt;,v1=&lt;hex&gt;</code>. The signature is
            an HMAC-SHA256 of <code>&lt;t&gt;.&lt;raw body&gt;</code>, keyed with your
            endpoint&apos;s signing secret (the whole <code>whsec_...</code> value).
          </p>
          <ul>
            <li>Compute it over the raw body, before parsing JSON.</li>
            <li>Compare with a constant-time comparison.</li>
            <li>Reject timestamps more than five minutes from now.</li>
            <li>
              While you rotate a secret, the header carries one <code>v1</code> per active secret.
              Accept the request if any of them matches.
            </li>
          </ul>
          <h3>Node.js</h3>
          <CodeBlock className="mt-3">{verifyNode}</CodeBlock>
          <h3>Python</h3>
          <CodeBlock className="mt-3">{verifyPython}</CodeBlock>
          <h3>PHP</h3>
          <CodeBlock className="mt-3">{verifyPhp}</CodeBlock>
        </>
      ),
    },
    {
      id: "test-mode",
      label: "Test mode and going live",
      content: (
        <>
          <ul>
            <li>
              Test keys send payments to the network sandboxes. No real money moves and no real
              phone is prompted.
            </li>
            <li>Airtel Money test mode is not available yet.</li>
            <li>
              Test and live data never mix: test payments, messages and webhooks only appear with
              test keys.
            </li>
            <li>
              To go live, verify your organisation in the dashboard, create a <code>kv_live_</code>{" "}
              key and a live webhook endpoint, and swap the key on your server. Live payments open
              once MTN and Airtel certification is complete.
            </li>
          </ul>
        </>
      ),
    },
    {
      id: "messages",
      label: "SMS and email",
      content: (
        <>
          <CodeBlock className="mt-3">{`curl -X POST $KIVANTA_API_URL/v1/messages \\
  -H "Authorization: Bearer $KIVANTA_SECRET_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{
    "channel": "sms",
    "to": "+256772418093",
    "body": "Your order 1042 is ready for collection."
  }'`}</CodeBlock>
          <ul>
            <li>
              <code>channel</code> is <code>sms</code> or <code>email</code>; emails also take a{" "}
              <code>subject</code>.
            </li>
            <li>
              Messages use your organisation&apos;s SMS or email credits. A test key uses test
              credits and the provider&apos;s sandbox.
            </li>
            <li>
              The response is <code>queued</code>. Check delivery with{" "}
              <code>GET /v1/messages/{"{id}"}</code>: <code>queued</code>, <code>sent</code>,{" "}
              <code>delivered</code> or <code>failed</code>.
            </li>
          </ul>
        </>
      ),
    },
    {
      id: "errors",
      label: "Errors",
      content: (
        <>
          <p>Errors use one shape, with a stable code to branch on:</p>
          <CodeBlock className="mt-3">{`{
  "error": {
    "code": "validation_failed",
    "message": "validation failed",
    "details": [{ "field": "phone", "message": "must be a Ugandan mobile number" }]
  }
}`}</CodeBlock>
          <div className="mt-3 overflow-x-auto">
            <table className="w-full text-ui">
              <thead>
                <tr className="border-b border-border text-left">
                  <th className="py-2 pr-4 font-medium">Status</th>
                  <th className="py-2 pr-4 font-medium">Code</th>
                  <th className="py-2 font-medium">What to do</th>
                </tr>
              </thead>
              <tbody className="text-muted-foreground [&_td]:py-2 [&_td]:pr-4 [&_tr]:border-b [&_tr]:border-border">
                <tr>
                  <td>401</td>
                  <td>
                    <code>unauthenticated</code>
                  </td>
                  <td>Missing, wrong or revoked key.</td>
                </tr>
                <tr>
                  <td>403</td>
                  <td>
                    <code>forbidden</code>
                  </td>
                  <td>
                    The key can&apos;t do this, for example a live action before verification.
                  </td>
                </tr>
                <tr>
                  <td>403</td>
                  <td>
                    <code>plan_limit_reached</code>
                  </td>
                  <td>
                    A plan limit was reached; <code>plan_limit</code> says which.
                  </td>
                </tr>
                <tr>
                  <td>404</td>
                  <td>
                    <code>not_found</code>
                  </td>
                  <td>No such payment or message for this key.</td>
                </tr>
                <tr>
                  <td>409</td>
                  <td>
                    <code>conflict</code>, <code>precondition_failed</code>
                  </td>
                  <td>The request clashes with the current state; the message says why.</td>
                </tr>
                <tr>
                  <td>422</td>
                  <td>
                    <code>validation_failed</code>
                  </td>
                  <td>
                    Fix the fields listed in <code>details</code>.
                  </td>
                </tr>
                <tr>
                  <td>429</td>
                  <td>
                    <code>rate_limited</code>
                  </td>
                  <td>
                    Wait the seconds in <code>Retry-After</code>, then retry.
                  </td>
                </tr>
                <tr>
                  <td>5xx</td>
                  <td>
                    <code>internal_error</code>
                  </td>
                  <td>
                    Retry with the same <code>Idempotency-Key</code>.
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </>
      ),
    },
    {
      id: "rate-limits",
      label: "Rate limits",
      content: (
        <>
          <p>
            Requests are limited per organisation per minute, by plan (see{" "}
            <a href="/pricing">Pricing</a>, under API limits). Over the limit you get{" "}
            <code>429 rate_limited</code> with a <code>Retry-After</code> header in seconds.
          </p>
        </>
      ),
    },
    {
      id: "conventions",
      label: "Conventions",
      content: (
        <>
          <ul>
            <li>
              Base path <code>/v1</code>. Request and response bodies are JSON.
            </li>
            <li>Timestamps are ISO 8601 in UTC. Amounts are whole numbers in minor units.</li>
            <li>
              Every response has an <code>x-request-id</code> header. Include it when you contact
              support.
            </li>
            <li>
              Full field reference: <a href={publicEnv.apiDocsUrl}>API reference</a>.
            </li>
            <li>
              Stuck? Email <a href={`mailto:${site.supportEmail}`}>{site.supportEmail}</a>.
            </li>
          </ul>
        </>
      ),
    },
  ];
  return (
    <>
      <PageHero
        title="Connect your app to Kivanta"
        description="Request mobile money payments from your server, get told the outcome by a signed webhook, and send SMS and email to your customers."
      />
      <div className={`${container} pb-20`}>
        <DocsSections sections={sections} />
      </div>
      <ClosingCta
        title="Build with Kivanta"
        description="Create a developer account to get test keys today. Live payments open once MTN and Airtel certification is complete."
      />
    </>
  );
}
