import type { Metadata } from "next";
import Link from "next/link";

import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { CodeBlock } from "@/features/developer/code-block";

export const metadata: Metadata = { title: "Quick start" };

const link = "font-medium text-primary hover:underline";

export default function QuickStartPage() {
  return (
    <div className="grid max-w-3xl gap-6">
      <PageHeader
        title="Quick start"
        label={<TestDataLabel />}
        description="Authenticate with a test key and make your first request. Payment endpoints arrive with the first mobile money integration."
      />
      <Step n={1} title="Create a project and a test key">
        <p>
          Open{" "}
          <Link href="/dashboard/developer/projects" className={link}>
            Projects
          </Link>
          , choose a project and select <strong>Create key</strong> with the <strong>Test</strong>{" "}
          environment. Copy the key when it is shown: Kivanta stores only a hash, so it can&apos;t
          be shown again.
        </p>
      </Step>
      <Step n={2} title="Keep the key on your server">
        <p>
          Keys are secret. Use them only from your backend, never in a browser or mobile app. Put
          the key and the API address in environment variables:
        </p>
        <CodeBlock>{`export KIVANTA_API_URL="<the Kivanta API address>"
export KIVANTA_TEST_KEY="kv_test_…"`}</CodeBlock>
      </Step>
      <Step n={3} title="Check your key">
        <p>
          Send the key as a bearer token. The introspect endpoint has no side effects and tells you
          which project and environment the key belongs to.
        </p>
        <CodeBlock method="GET">{`curl "$KIVANTA_API_URL/v1/credentials/introspect" \\
  -H "Authorization: Bearer $KIVANTA_TEST_KEY"`}</CodeBlock>
        <p>A valid key returns:</p>
        <CodeBlock>{`{
  "data": {
    "credential_id": "…",
    "project_id": "…",
    "organization_id": "…",
    "environment": "sandbox",
    "scopes": []
  }
}`}</CodeBlock>
        <p>
          A revoked or unknown key, or a key of an archived project, returns{" "}
          <code className="font-mono text-code">401</code>.
        </p>
      </Step>
      <Step n={4} title="Go live">
        <p>
          Test keys never move real money. Live keys (
          <code className="font-mono text-code">kv_live_</code>) need your organisation to be{" "}
          <Link href="/dashboard/developer/verification" className={link}>
            verified
          </Link>{" "}
          and live access enabled for the project by the Kivanta team.
        </p>
      </Step>
    </div>
  );
}

function Step({ n, title, children }: { n: number; title: string; children: React.ReactNode }) {
  return (
    <Card>
      <CardHeader>
        <CardDescription>Step {n}</CardDescription>
        <CardTitle>{title}</CardTitle>
      </CardHeader>
      <CardContent className="grid gap-3 text-ui">{children}</CardContent>
    </Card>
  );
}
