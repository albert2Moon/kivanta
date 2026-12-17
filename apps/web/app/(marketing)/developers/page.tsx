import { Code2, KeyRound, Layers, ScrollText, Smartphone, Webhook } from "lucide-react";
import type { Metadata } from "next";

import { CtaLink, FeatureGrid, PageHero, Section } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Developers" };

export default function DevelopersPage() {
  return (
    <>
      <PageHero
        title="An API designed for production from the first request"
        description="Organizations, projects, sandbox and live environments, hashed secret keys and an OpenAPI specification — with payment and messaging APIs on the way."
      >
        <CtaLink href="/auth/register">Create a developer account</CtaLink>
        <CtaLink href="/documentation" variant="outline">
          Read the docs
        </CtaLink>
      </PageHero>
      <Section title="Capabilities">
        <FeatureGrid
          features={[
            {
              icon: Layers,
              title: "Multiple projects",
              description:
                "Run several products from one organization, each with independent credentials and records.",
              status: "early-access",
            },
            {
              icon: KeyRound,
              title: "Sandbox and live keys",
              description:
                "kv_test_ and kv_live_ secret keys; live keys require a verified organization.",
              status: "early-access",
            },
            {
              icon: Code2,
              title: "OpenAPI 3.1",
              description: "Spec and interactive reference generated from the API source.",
              status: "early-access",
            },
            {
              icon: Smartphone,
              title: "Collections API",
              description: "Normalised mobile money collections across providers.",
              status: "planned",
            },
            {
              icon: Webhook,
              title: "Signed webhooks",
              description: "Kivanta-Signature: t=…,v1=HMAC-SHA256 over the raw body.",
              status: "planned",
            },
            {
              icon: ScrollText,
              title: "Logs and usage",
              description: "Request logs and usage analytics per project.",
              status: "planned",
            },
          ]}
        />
      </Section>
    </>
  );
}
