import { Code2, KeyRound, Layers, ScrollText, Smartphone, Webhook } from "lucide-react";
import type { Metadata } from "next";

import { CodePanel, CtaLink, FeatureGrid, Section } from "@/components/marketing/blocks";
import { publicEnv } from "@/lib/public-env";

export const metadata: Metadata = { title: "Developers" };

export default function DevelopersPage() {
  return (
    <>
      <div className="mx-auto grid max-w-6xl items-start gap-12 px-6 pt-16 pb-12 sm:pt-20 lg:grid-cols-2 lg:px-8">
        <div>
          <h1 className="max-w-prose text-display">One API for MTN and Airtel mobile money</h1>
          <p className="mt-4 max-w-prose text-body text-muted-foreground">
            Organisations, projects, sandbox and live environments, hashed secret keys and an
            OpenAPI specification are available now. Collections and webhooks are in development and
            will appear in the same API.
          </p>
          <div className="mt-8 flex flex-wrap gap-3">
            <CtaLink href="/auth/register">Create a developer account</CtaLink>
            <CtaLink href="/documentation" variant="outline">
              Read the docs
            </CtaLink>
          </div>
        </div>
        <CodePanel
          title="Check your sandbox key"
          method="GET"
        >{`$ curl https://api.kivanta.example/v1/credentials/introspect \\
    -H "Authorization: Bearer $KIVANTA_SECRET_KEY"

{
  "data": {
    "credential_id": "0193…",
    "project_id": "0193…",
    "environment": "sandbox",
    "scopes": []
  }
}`}</CodePanel>
      </div>
      <Section
        title="Platform"
        description="What exists today and what is being built. Hostnames in examples are illustrative."
      >
        <FeatureGrid
          features={[
            {
              icon: Layers,
              title: "Projects and environments",
              description:
                "Several projects per organisation, each with independent sandbox and live credentials and records.",
              status: "early-access",
            },
            {
              icon: KeyRound,
              title: "Secret keys",
              description:
                "kv_test_ and kv_live_ keys, shown once and stored only as SHA-256 hashes. Live keys require a verified organisation.",
              status: "early-access",
            },
            {
              icon: Code2,
              title: "OpenAPI 3.1",
              description:
                "Specification and interactive reference generated from the API source, plus a typed TypeScript client.",
              status: "early-access",
            },
            {
              icon: Smartphone,
              title: "Collections API",
              description:
                "Normalised mobile money collections with idempotency keys and provider-verified outcomes.",
              status: "planned",
            },
            {
              icon: Webhook,
              title: "Signed webhooks",
              description:
                "Kivanta-Signature: t=…,v1=HMAC-SHA256 over the raw body, with replay protection and retries.",
              status: "planned",
            },
            {
              icon: ScrollText,
              title: "Request logs and usage",
              description:
                "Every API call made with your keys, secrets redacted, with usage per project.",
              status: "planned",
            },
          ]}
        />
      </Section>
      <Section
        title="Webhook signatures"
        description="Verify every event with a constant-time comparison and reject timestamps older than five minutes."
      >
        <CodePanel title="Header format">{`Kivanta-Signature: t=1700000000,v1=<hex HMAC-SHA256(secret, "<t>.<raw body>")>`}</CodePanel>
        <p className="mt-6 text-body text-muted-foreground">
          Full reference:{" "}
          <a
            className="font-medium text-primary underline-offset-4 hover:underline"
            href={publicEnv.apiDocsUrl}
          >
            API reference
          </a>
          .
        </p>
      </Section>
    </>
  );
}
