import { Bell, FileText, Link2, QrCode, Users, Wallet } from "lucide-react";
import type { Metadata } from "next";

import {
  CtaLink,
  EarlyAccessNote,
  FeatureGrid,
  PageHero,
  Section,
} from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Businesses" };

export default function BusinessesPage() {
  return (
    <>
      <PageHero
        title="Get paid by mobile money and keep customers updated"
        description="Set up your business and your team today. Payment links, QR codes and invoices appear in your dashboard as they launch."
      >
        <CtaLink href="/auth/register">Get early access</CtaLink>
      </PageHero>
      <div className="mx-auto max-w-6xl px-6 lg:px-8">
        <EarlyAccessNote />
      </div>
      <Section title="What you get">
        <FeatureGrid
          features={[
            {
              icon: Link2,
              title: "Payment links",
              description: "Share a link and get paid by mobile money.",
            },
            {
              icon: QrCode,
              title: "QR codes",
              description: "Printable codes for in-person payments.",
            },
            {
              icon: FileText,
              title: "Invoices",
              description: "Invoices your customers can pay from their phone.",
            },
            {
              icon: Wallet,
              title: "A ready-made payment page",
              description: "A payment page with your business name.",
            },
            {
              icon: Bell,
              title: "Instant payment alerts",
              description: "An SMS as soon as a payment arrives.",
            },
            {
              icon: Users,
              title: "Your team",
              description:
                "Give staff access with the right role: owner, admin, finance or viewer.",
            },
          ]}
        />
      </Section>
    </>
  );
}
