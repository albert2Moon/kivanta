import { BadgeCheck, Bell, Smartphone, Users } from "lucide-react";

import {
  ClosingCta,
  CtaLink,
  FeatureGrid,
  PageHero,
  Section,
  container,
} from "@/components/marketing/blocks";
import { Phone } from "@/components/marketing/phone";
import {
  InvoiceScreen,
  PayLinkScreen,
  QrScreen,
  invoiceSummary,
  payLinkSummary,
  qrSummary,
} from "@/components/marketing/phone-screens";
import { pageMetadata } from "@/lib/metadata";
import { holdLine } from "@/lib/site";

export const metadata = pageMetadata({
  title: "Payments",
  description:
    "Accept MTN Mobile Money and Airtel Money through payment links, QR codes, invoices and a ready-made payment page.",
  path: "/payments",
});

const ways = [
  {
    title: "Payment links",
    body: "Send a link by WhatsApp or SMS. Your customer picks their network, approves on their phone, and you see the payment straight away.",
    screen: <PayLinkScreen />,
    summary: payLinkSummary,
  },
  {
    title: "QR codes",
    body: "Print a code for your counter. Customers scan it, enter the amount and pay from their phone.",
    screen: <QrScreen />,
    summary: qrSummary,
    dark: true,
  },
  {
    title: "Invoices",
    body: "Bill a customer for several items. Every invoice has a way to pay by mobile money.",
    screen: <InvoiceScreen />,
    summary: invoiceSummary,
  },
];

export default function PaymentsPage() {
  return (
    <>
      <PageHero
        title="Get paid by mobile money, your way"
        description="MTN Mobile Money and Airtel Money, through payment links, QR codes, invoices and a ready-made payment page."
      >
        <CtaLink href="/auth/register">Get early access</CtaLink>
      </PageHero>
      <section aria-labelledby="ways" className={`${container} py-12 sm:py-16`}>
        <h2 id="ways" className="text-heading">
          Ways to get paid
        </h2>
        <ul className="mt-10 grid gap-12 md:grid-cols-3">
          {ways.map((w) => (
            <li key={w.title} className="flex flex-col gap-6">
              <Phone
                crop="top"
                size="md"
                summary={w.summary}
                screen={"dark" in w && w.dark ? "dark" : "light"}
                className="mx-auto"
              >
                {w.screen}
              </Phone>
              <div>
                <h3 className="text-subheading">{w.title}</h3>
                <p className="mt-2 text-body text-muted-foreground">{w.body}</p>
              </div>
            </li>
          ))}
        </ul>
        <p className="mt-10 text-ui text-muted-foreground">{holdLine}</p>
      </section>
      <Section title="Built in">
        <FeatureGrid
          columns={2}
          features={[
            {
              icon: Smartphone,
              title: "Both networks",
              description:
                "Customers pay with MTN Mobile Money or Airtel Money, into one dashboard.",
            },
            {
              icon: BadgeCheck,
              title: "Confirmed payments only",
              description: "A payment only shows as received once the network confirms it.",
            },
            {
              icon: Bell,
              title: "Instant updates",
              description: "Payments appear in your dashboard the moment they are confirmed.",
            },
            {
              icon: Users,
              title: "Your team",
              description: "Give staff the right role: owner, admin, finance or viewer.",
            },
          ]}
        />
      </Section>
      <ClosingCta />
    </>
  );
}
