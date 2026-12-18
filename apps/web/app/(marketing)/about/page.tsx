import type { Metadata } from "next";

import { PageHero, Prose } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "About" };

export default function AboutPage() {
  return (
    <>
      <PageHero
        title="Infrastructure for how Africa pays and communicates"
        description="Kivanta (working name) is building payment and business communication infrastructure, starting with mobile money in Uganda."
      />
      <Prose>
        <h2>What we are building</h2>
        <p>
          A single platform where developers integrate mobile money collections, signed webhooks and
          email/SMS messaging, and where businesses accept payments through links, QR codes and
          invoices without writing code.
        </p>
        <h2>Principles</h2>
        <ul>
          <li>
            A payment is only successful when the provider confirms it and we have verified that
            confirmation.
          </li>
          <li>
            Customer payments are held for 24 to 48 hours and then paid out to the number each
            business chooses, with every movement recorded in a ledger.
          </li>
          <li>Every organisation&apos;s data is isolated and every sensitive action is audited.</li>
          <li>We publish what is live, and label what is planned.</li>
        </ul>
        <h2>Where we are</h2>
        <p>
          Kivanta is pre-launch. Accounts, organizations, projects and API keys are available in
          early access. Payment provider integrations are in development and depend on provider
          agreements and certification.
        </p>
      </Prose>
    </>
  );
}
