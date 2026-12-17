import { Callout } from "@kivanta/ui";
import type { Metadata } from "next";

import { PageHero, Prose } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Privacy policy" };

export default function Page() {
  return (
    <>
      <PageHero
        title="Privacy policy"
        description="This document is being prepared and will be reviewed by legal counsel before launch."
      />
      <Prose>
        <Callout title="Draft — not yet in force">
          The final Privacy policy will be published before any live payments are processed. Until
          then, this page only lists the topics it will cover.
        </Callout>
        <h2>Topics this document will cover</h2>
        <ul>
          <li>
            What personal data we collect (account, organization and verification information) and
            why.
          </li>
          <li>How payment and messaging data is processed with providers.</li>
          <li>
            Data retention, security measures and your rights under the Uganda Data Protection and
            Privacy Act, 2019.
          </li>
          <li>How to contact us about your data.</li>
        </ul>
      </Prose>
    </>
  );
}
