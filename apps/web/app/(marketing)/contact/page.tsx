import type { Metadata } from "next";

import { CtaLink, PageHero, Prose } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Contact" };

export default function ContactPage() {
  return (
    <>
      <PageHero
        title="Talk to us"
        description="Public contact channels will be published at launch. During early access, create an account and we will reach out through the email you register with."
      >
        <CtaLink href="/auth/register">Join early access</CtaLink>
      </PageHero>
      <Prose>
        <h2>Partnerships and providers</h2>
        <p>
          Payment providers, aggregators and regulators interested in working with Kivanta can reach
          the team through early-access registration in the meantime.
        </p>
      </Prose>
    </>
  );
}
