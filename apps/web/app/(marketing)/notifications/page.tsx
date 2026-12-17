import { Bell, Coins, Mail, MessageSquare } from "lucide-react";
import type { Metadata } from "next";

import { EarlyAccessNote, FeatureGrid, PageHero, Section } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "SMS and email" };

export default function NotificationsPage() {
  return (
    <>
      <PageHero
        title="Keep your customers updated by SMS and email"
        description="Send receipts, reminders and your own messages. Buy SMS and email bundles for your business and share them across your projects."
      />
      <div className="mx-auto max-w-6xl px-6 lg:px-8">
        <EarlyAccessNote />
      </div>
      <Section
        title="What you can send"
        description="Messages are sent separately from payments, so a delayed message never holds up a payment."
      >
        <FeatureGrid
          columns={2}
          features={[
            {
              icon: MessageSquare,
              title: "SMS",
              description: "Receipts, reminders and updates to your customers' phones.",
            },
            {
              icon: Mail,
              title: "Email",
              description: "Receipts and invoices in your customers' inbox.",
            },
            {
              icon: Bell,
              title: "Instant payment alerts",
              description: "Automatic messages when a payment arrives.",
            },
            {
              icon: Coins,
              title: "SMS and email bundles",
              description: "Bought by your business and shared across your projects.",
            },
          ]}
        />
      </Section>
    </>
  );
}
