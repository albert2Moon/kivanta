import type { Route } from "next";

import { ClosingCta, CtaLink, PageHero, Prose } from "@/components/marketing/blocks";
import { pageMetadata } from "@/lib/metadata";
import { site } from "@/lib/site";

export const metadata = pageMetadata({
  title: "Contact",
  description: "Email, call or WhatsApp the Kivanta team in Kampala.",
  path: "/contact",
});

export default function ContactPage() {
  return (
    <>
      <PageHero
        title="Talk to a person"
        description="Questions about getting paid, pricing or the API? Email, call or WhatsApp us and someone on the team will reply."
      >
        <CtaLink href={`mailto:${site.supportEmail}` as Route}>Email {site.supportEmail}</CtaLink>
        <CtaLink href="/auth/register" variant="outline">
          Join early access
        </CtaLink>
      </PageHero>
      <Prose>
        <h2>Support</h2>
        <ul>
          <li>
            Email: <a href={`mailto:${site.supportEmail}`}>{site.supportEmail}</a>
          </li>
          <li>
            Phone: <a href={`tel:+${site.supportPhoneIntl}`}>{site.supportPhone}</a>
          </li>
          <li>
            WhatsApp: <a href={`https://wa.me/${site.supportPhoneIntl}`}>{site.supportPhone}</a>
          </li>
        </ul>
        <h2>Partnerships and providers</h2>
        <p>
          Payment providers, aggregators and regulators can reach us at{" "}
          {site.partnershipsEmail ? (
            <a href={`mailto:${site.partnershipsEmail}`}>{site.partnershipsEmail}</a>
          ) : (
            <a href={`mailto:${site.supportEmail}`}>{site.supportEmail}</a>
          )}
          .
        </p>
      </Prose>
      <ClosingCta />
    </>
  );
}
