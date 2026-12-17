import type { Metadata } from "next";

import { PageHero, Prose } from "@/components/marketing/blocks";
import { Card, CardContent } from "@/components/ui/card";
import { publicEnv } from "@/lib/public-env";

export const metadata: Metadata = { title: "Documentation" };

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
            Successful responses are wrapped in <code>{`{ "data": … }`}</code>; errors use{" "}
            <code>{`{ "error": { "code", "message", "details" } }`}</code>.
          </li>
          <li>
            Every response includes an <code>x-request-id</code> header — include it when contacting
            support.
          </li>
          <li>Timestamps are ISO 8601 in UTC. Money amounts are integers in minor units.</li>
        </ul>
        <h2>Authentication</h2>
        <ul>
          <li>
            Server-to-server: project secret keys (<code>kv_test_…</code>, <code>kv_live_…</code>)
            as a bearer token. Never embed them in browser or mobile apps.
          </li>
          <li>Live keys are only issued to verified organisations.</li>
        </ul>
        <h2>Webhooks (planned)</h2>
        <p>
          Events will be signed with{" "}
          <code>Kivanta-Signature: t=&lt;unix&gt;,v1=&lt;hex HMAC-SHA256&gt;</code> computed over{" "}
          <code>&lt;t&gt;.&lt;raw body&gt;</code>. Verify with a constant-time comparison and reject
          timestamps older than five minutes.
        </p>
      </Prose>
    </>
  );
}
