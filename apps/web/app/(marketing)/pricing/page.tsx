import type { Metadata } from "next";

import { PageHero, Prose } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Pricing" };

export default function PricingPage() {
  return (
    <>
      <PageHero
        title="Prices will be published before launch"
        description="We won't charge for anything you can't use yet. Final prices depend on our agreements with the networks and will be published in full before launch."
      />
      <Prose>
        <h2>How pricing will work</h2>
        <ul>
          <li>
            <strong>Payments:</strong> a small fee on each payment you receive.
          </li>
          <li>
            <strong>SMS and email:</strong> bundles your business buys in advance, separately for
            SMS and email.
          </li>
          <li>
            <strong>Plans:</strong> optional plans for extra business tools and higher limits.
          </li>
        </ul>
        <h2>During early access</h2>
        <p>
          Creating an account, setting up your business and building in test mode are free. No live
          payments can be made yet.
        </p>
      </Prose>
    </>
  );
}
