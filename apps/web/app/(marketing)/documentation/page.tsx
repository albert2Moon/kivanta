import { ClosingCta, CodeBlock, PageHero, Prose } from "@/components/marketing/blocks";
import { Card, CardContent } from "@/components/ui/card";
import { pageMetadata } from "@/lib/metadata";
import { publicEnv } from "@/lib/public-env";

export const metadata = pageMetadata({
  title: "Documentation",
  description: "Conventions, authentication and webhook signatures for the Kivanta API.",
  path: "/documentation",
});

export default function DocumentationPage() {
  return (
    <>
      <PageHero
        title="API documentation"
        description="The Kivanta API is described by an OpenAPI specification generated from the API source, so the reference always matches what is deployed."
      />
      <Prose>
        <Card>
          <CardContent>
            <p className="!mt-0 font-medium text-foreground">Interactive API reference</p>
            <p>
              Browse endpoints, schemas and authentication:{" "}
              <a
                className="font-medium text-primary underline-offset-4 hover:underline"
                href={publicEnv.apiDocsUrl}
              >
                open the API reference
              </a>
              .
            </p>
          </CardContent>
        </Card>
        <h2>Conventions</h2>
        <ul>
          <li>
            Base path <code>/v1</code>; JSON request and response bodies.
          </li>
          <li>
            Every response includes an <code>x-request-id</code> header, so include it when
            contacting support.
          </li>
          <li>Timestamps are ISO 8601 in UTC. Money amounts are integers in minor units.</li>
        </ul>
        <p>Successful responses are wrapped in a data object:</p>
        <CodeBlock className="mt-3">{`{
  "data": { ... }
}`}</CodeBlock>
        <p>Errors use the same shape every time:</p>
        <CodeBlock className="mt-3">{`{
  "error": {
    "code": "validation_failed",
    "message": "A readable explanation",
    "details": { ... }
  }
}`}</CodeBlock>
        <h2>Authentication</h2>
        <ul>
          <li>
            Server-to-server: project secret keys (<code>kv_test_…</code>, <code>kv_live_…</code>)
            as a bearer token. Never embed them in browser or mobile apps.
          </li>
          <li>Live keys are only issued to verified organisations.</li>
        </ul>
        <h2>Webhook signatures (in development)</h2>
        <p>Every event will carry a signature header:</p>
        <CodeBlock className="mt-3">{`Kivanta-Signature: t=1700000000,v1=<hex>

v1 = hex(HMAC-SHA256(webhook_secret, "<t>.<raw body>"))`}</CodeBlock>
        <p>
          Recompute the signature over the raw request body, compare it with a constant-time
          comparison, and reject timestamps older than five minutes.
        </p>
      </Prose>
      <ClosingCta />
    </>
  );
}
