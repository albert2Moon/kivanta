import { ClosingCta, PageHero, Prose } from "@/components/marketing/blocks";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { pageMetadata } from "@/lib/metadata";

export const metadata = pageMetadata({
  title: "Terms of service",
  description: "Kivanta terms of service. The full terms are being finalised.",
  path: "/terms",
});

export default function Page() {
  return (
    <>
      <PageHero
        title="Terms of service"
        description="This document is being prepared and will be reviewed by legal counsel before launch."
      />
      <Prose>
        <Alert>
          <AlertTitle>Draft, not yet in force</AlertTitle>
          <AlertDescription>
            The final Terms of service will be published before any live payments are processed.
            Until then, this page only lists the topics it will cover.
          </AlertDescription>
        </Alert>
        <h2>Topics this document will cover</h2>
        <ul>
          <li>Eligibility, accounts and organisation responsibilities.</li>
          <li>Acceptable use, prohibited businesses and verification requirements.</li>
          <li>Fees, credits and subscriptions.</li>
          <li>Liability, suspension and termination.</li>
        </ul>
      </Prose>
      <ClosingCta />
    </>
  );
}
