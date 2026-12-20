import { Code2, KeyRound, Layers, ScrollText, Smartphone, Webhook } from "lucide-react";
import {
  ClosingCta,
  CodePanel,
  CtaLink,
  FeatureGrid,
  Section,
  collectionRequestExample,
} from "@/components/marketing/blocks";
import { pageMetadata } from "@/lib/metadata";

export const metadata = pageMetadata({
  title: "Developers",
  description:
    "One API for MTN Mobile Money and Airtel Money collections in Uganda, with sandbox keys and an OpenAPI reference.",
  path: "/developers",
});

export default function DevelopersPage() {
  return (
    <>
      <div className="mx-auto grid max-w-6xl items-start gap-12 px-6 pt-12 pb-14 sm:pt-20 sm:pb-16 lg:grid-cols-2 lg:px-8">
        <div>
          <h1 className="max-w-prose text-title sm:text-display">
            One API for MTN and Airtel mobile money
          </h1>
          <p className="mt-4 max-w-prose text-body text-muted-foreground">
            Request MTN Mobile Money and Airtel Money payments, get signed webhooks and send SMS and
            email from your server. Everything works in test mode today; live payments open once MTN
            and Airtel certification is complete.
          </p>
          <div className="mt-8 flex flex-wrap gap-3">
            <CtaLink href="/auth/register">Create a developer account</CtaLink>
            <CtaLink href="/documentation" variant="outline">
              Read the docs
            </CtaLink>
          </div>
        </div>
        <CodePanel title="Create a collection request" method="POST" preview>
          {collectionRequestExample}
        </CodePanel>
      </div>
      <Section title="Platform" description="What exists today and what is being built.">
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
              title: "Payments API",
              description:
                "Request mobile money payments with idempotency keys. A payment only succeeds once the network confirms it.",
              status: "early-access",
            },
            {
              icon: Webhook,
              title: "Signed webhooks",
              description:
                "Every outcome is sent to your server, signed with HMAC-SHA256 and retried for up to two days.",
              status: "early-access",
            },
            {
              icon: ScrollText,
              title: "Request logs and usage",
              description:
                "Every API call made with your keys, secrets redacted, with usage per project.",
              status: "early-access",
            },
          ]}
        />
      </Section>
      <ClosingCta
        title="Build with Kivanta"
        description="Create a developer account to get sandbox keys today. Collections go live once MTN and Airtel certification is complete."
      />
    </>
  );
}
