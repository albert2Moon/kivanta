import { BadgeCheck, FileText, Link2, QrCode, Smartphone, Wallet } from "lucide-react";
import type { Metadata } from "next";

import {
  CtaLink,
  EarlyAccessNote,
  FeatureGrid,
  PageHero,
  Section,
} from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Payments" };

export default function PaymentsPage() {
  return (
    <>
      <PageHero
        title="Payments your customers can make from their phone"
        description="MTN Mobile Money and Airtel Money, through payment links, QR codes, invoices and a ready-made payment page."
      >
        <CtaLink href="/auth/register">Get early access</CtaLink>
      </PageHero>
      <div className="mx-auto max-w-6xl px-6 lg:px-8">
        <EarlyAccessNote />
      </div>
      <Section title="Ways to get paid">
        <FeatureGrid
          features={[
            {
              icon: Link2,
              title: "Payment links",
              description: "Send a link and your customer pays in a few taps.",
            },
            {
              icon: QrCode,
              title: "QR codes",
              description: "Customers scan at your counter and pay.",
            },
            {
              icon: FileText,
              title: "Invoices",
              description: "Bill customers, with a way to pay on every invoice.",
            },
            {
              icon: Wallet,
              title: "A ready-made payment page",
              description: "A Kivanta page with your business name, ready to share.",
            },
            {
              icon: Smartphone,
              title: "Both networks",
              description: "Your customers can pay with MTN or Airtel.",
            },
            {
              icon: BadgeCheck,
              title: "Confirmed payments only",
              description: "A payment only shows as received once the network confirms it.",
            },
          ]}
        />
      </Section>
    </>
  );
}
