import { Callout } from "@kivanta/ui";
import type { Metadata } from "next";

import { PageHero, Prose } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Terms of service" };

export default function Page() {
  return (
    <>
      <PageHero
        title="Terms of service"
        description="This document is being prepared and will be reviewed by legal counsel before launch."
      />
      <Prose>
        <Callout title="Draft — not yet in force">
          The final Terms of service will be published before any live payments are processed. Until
          then, this page only lists the topics it will cover.
        </Callout>
        <h2>Topics this document will cover</h2>
        <ul>
          <li>Eligibility, accounts and organization responsibilities.</li>
          <li>Acceptable use, prohibited businesses and verification requirements.</li>
          <li>Fees, credits and subscriptions.</li>
          <li>Liability, suspension and termination.</li>
        </ul>
      </Prose>
    </>
  );
}
