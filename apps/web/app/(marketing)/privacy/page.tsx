import { ClosingCta, PageHero, Prose } from "@/components/marketing/blocks";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { pageMetadata } from "@/lib/metadata";

export const metadata = pageMetadata({
  title: "Privacy policy",
  description: "How Kivanta will handle your data. The full notice is being finalised.",
  path: "/privacy",
});

export default function Page() {
  return (
    <>
      <PageHero
        title="Privacy policy"
        description="This document is being prepared and will be reviewed by legal counsel before launch."
      />
      <Prose>
        <Alert>
          <AlertTitle>Draft, not yet in force</AlertTitle>
          <AlertDescription>
            The final Privacy policy will be published before any live payments are processed. Until
            then, this page only lists the topics it will cover.
          </AlertDescription>
        </Alert>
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
      <ClosingCta />
    </>
  );
}
