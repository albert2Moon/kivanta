import { Building2, FileText, Link2, QrCode, Users, Wallet } from "lucide-react";
import type { Metadata } from "next";

import { CtaLink, FeatureGrid, PageHero, Section } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Businesses" };

export default function BusinessesPage() {
  return (
    <>
      <PageHero
        title="Accept mobile money without a developer"
        description="Set up your business profile and team today. Payment links, QR codes, invoices and hosted checkout will appear in your dashboard as they launch."
      >
        <CtaLink href="/auth/register">Register your business</CtaLink>
      </PageHero>
      <Section title="Tools for businesses">
        <FeatureGrid
          features={[
            {
              icon: Building2,
              title: "Business profile",
              description: "Your business details and verification status in one place.",
              status: "early-access",
            },
            {
              icon: Users,
              title: "Team access",
              description: "Members with roles such as owner, admin, finance and viewer.",
              status: "early-access",
            },
            {
              icon: Link2,
              title: "Payment links",
              description: "Share a link and get paid by mobile money.",
              status: "planned",
            },
            {
              icon: QrCode,
              title: "QR codes",
              description: "Printable codes for in-person payments.",
              status: "planned",
            },
            {
              icon: FileText,
              title: "Invoices",
              description: "Invoices with built-in payment links.",
              status: "planned",
            },
            {
              icon: Wallet,
              title: "Hosted checkout",
              description: "A Kivanta-hosted payment page with your branding.",
              status: "planned",
            },
          ]}
        />
      </Section>
    </>
  );
}
