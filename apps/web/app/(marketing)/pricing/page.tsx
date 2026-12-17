import type { Metadata } from "next";

import { PageHero, Prose } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Pricing" };

export default function PricingPage() {
  return (
    <>
      <PageHero
        title="Pricing will be published before launch"
        description="We will not charge for anything that is not live. Final prices depend on provider agreements and will be published in full before general availability."
      />
      <Prose>
        <h2>How pricing will be structured</h2>
        <ul>
          <li>
            <strong>Payments:</strong> a per-transaction fee on successful collections.
          </li>
          <li>
            <strong>Email and SMS:</strong> prepaid credits owned by your organization, bought
            separately per channel.
          </li>
          <li>
            <strong>Subscriptions:</strong> optional plans for advanced business tools and higher
            limits.
          </li>
        </ul>
        <h2>During early access</h2>
        <p>
          Building in sandbox — organizations, projects and test API keys — is free. No live
          payments can be made yet.
        </p>
      </Prose>
    </>
  );
}
