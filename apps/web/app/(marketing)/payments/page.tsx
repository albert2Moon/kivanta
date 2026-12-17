import {
  BadgeCheck,
  Repeat,
  RefreshCw,
  Route as RouteIcon,
  ShieldCheck,
  Smartphone,
} from "lucide-react";
import type { Metadata } from "next";

import { CtaLink, FeatureGrid, PageHero, Section } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Payments" };

export default function PaymentsPage() {
  return (
    <>
      <PageHero
        title="Mobile money collections with verified outcomes"
        description="One API and one dashboard for MTN Mobile Money and Airtel Money in Uganda. Integrations are in development and not yet live."
      >
        <CtaLink href="/auth/register">Create an account</CtaLink>
      </PageHero>
      <Section
        title="How the payment engine is designed"
        description="The rules below are encoded in the platform's payment domain today, ahead of the first provider integration."
      >
        <FeatureGrid
          features={[
            {
              icon: Smartphone,
              title: "Collections",
              description:
                "Request a payment from a customer's mobile money wallet; the customer approves on their phone.",
              status: "planned",
            },
            {
              icon: RouteIcon,
              title: "Provider routing",
              description:
                "A provider adapter interface lets MTN, Airtel and future providers be added independently.",
              status: "planned",
            },
            {
              icon: BadgeCheck,
              title: "Success only when verified",
              description:
                "A payment can only move to succeeded with verified provider evidence — never from an unverified callback.",
              status: "planned",
            },
            {
              icon: Repeat,
              title: "Idempotency",
              description:
                "Retried requests with the same idempotency key never create a second charge.",
              status: "planned",
            },
            {
              icon: RefreshCw,
              title: "Reconciliation",
              description:
                "Late provider confirmations are detected and applied by scheduled reconciliation.",
              status: "planned",
            },
            {
              icon: ShieldCheck,
              title: "Integer money",
              description:
                "Amounts are stored in minor currency units as integers — never floating point.",
              status: "planned",
            },
          ]}
        />
      </Section>
    </>
  );
}
