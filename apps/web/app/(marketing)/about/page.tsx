import { ClosingCta, PageHero, Prose } from "@/components/marketing/blocks";
import { pageMetadata } from "@/lib/metadata";
import { site } from "@/lib/site";

export const metadata = pageMetadata({
  title: "About",
  description:
    "Kivanta is building payments and customer messaging for businesses, starting with mobile money in Uganda.",
  path: "/about",
});

export default function AboutPage() {
  return (
    <>
      <PageHero
        title="Infrastructure for how Africa pays and communicates"
        description="Kivanta is building payment and business communication infrastructure, starting with mobile money in Uganda."
      />
      <Prose>
        <h2>What we are building</h2>
        <p>
          One place where businesses accept mobile money through links, QR codes and invoices
          without writing code, and where developers add collections, signed webhooks and SMS and
          email to their own apps.
        </p>
        <h2>Principles</h2>
        <ul>
          <li>
            A payment is only successful when the network confirms it and we have verified that
            confirmation.
          </li>
          <li>
            Customer payments are held for 24 to 48 hours and then paid out to the number each
            business chooses, with every movement recorded in a ledger.
          </li>
          <li>Every business&apos;s data is kept separate and every sensitive action is logged.</li>
          <li>We say what is live, and label what is planned.</li>
        </ul>
        <h2>Who&apos;s behind Kivanta</h2>
        <p>
          {site.legalName ?? site.name} is a small team based in {site.city}, Uganda. You can reach
          us directly at <a href={`mailto:${site.supportEmail}`}>{site.supportEmail}</a> or on{" "}
          <a href={`tel:+${site.supportPhoneIntl}`}>{site.supportPhone}</a> (calls and WhatsApp).
        </p>
        {site.registrationNumber ? <p>Registration number: {site.registrationNumber}.</p> : null}
        <h2>Where we are</h2>
        <p>
          Kivanta is in early access. You can create an account, set up your business and invite
          your team today. Payments open once MTN and Airtel certification is complete.
        </p>
      </Prose>
      <ClosingCta />
    </>
  );
}
