import { ClosingCta, PageHero, container } from "@/components/marketing/blocks";
import { ContactForm } from "@/components/marketing/contact-form";
import { pageMetadata } from "@/lib/metadata";
import { site } from "@/lib/site";

export const metadata = pageMetadata({
  title: "Contact",
  description: "Send the Kivanta team a message, or email, call or WhatsApp us in Kampala.",
  path: "/contact",
});

const link = "font-medium text-foreground underline underline-offset-4 hover:text-primary";

export default function ContactPage() {
  return (
    <>
      <PageHero
        title="Talk to a person"
        description="Questions about getting paid, pricing or the API? Send us a message and someone on the team will reply."
      />
      <div className={`${container} grid gap-12 pb-16 lg:grid-cols-[minmax(0,1fr)_18rem]`}>
        <ContactForm supportEmail={site.supportEmail} />
        <aside className="grid content-start gap-8 text-body">
          <div>
            <h2 className="text-subheading">Other ways to reach us</h2>
            <dl className="mt-3 grid gap-3">
              <div>
                <dt className="text-caption text-muted-foreground">Email</dt>
                <dd>
                  <a className={link} href={`mailto:${site.supportEmail}`}>
                    {site.supportEmail}
                  </a>
                </dd>
              </div>
              <div>
                <dt className="text-caption text-muted-foreground">Phone</dt>
                <dd>
                  <a className={link} href={`tel:+${site.supportPhoneIntl}`}>
                    {site.supportPhone}
                  </a>
                </dd>
              </div>
              <div>
                <dt className="text-caption text-muted-foreground">WhatsApp</dt>
                <dd>
                  <a className={link} href={`https://wa.me/${site.supportPhoneIntl}`}>
                    {site.supportPhone}
                  </a>
                </dd>
              </div>
            </dl>
          </div>
          <div>
            <h2 className="text-subheading">Partnerships and providers</h2>
            <p className="mt-2 text-muted-foreground">
              Payment providers, aggregators and regulators: choose &ldquo;Partnerships&rdquo; in
              the form
              {site.partnershipsEmail ? (
                <>
                  , or email{" "}
                  <a className={link} href={`mailto:${site.partnershipsEmail}`}>
                    {site.partnershipsEmail}
                  </a>
                </>
              ) : null}
              .
            </p>
          </div>
          <p className="text-muted-foreground">Based in {site.city}, Uganda.</p>
        </aside>
      </div>
      <ClosingCta />
    </>
  );
}
