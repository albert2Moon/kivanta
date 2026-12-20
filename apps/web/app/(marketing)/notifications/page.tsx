import { Coins, Mail, MessageSquare, Receipt } from "lucide-react";

import { ClosingCta, FeatureGrid, PageHero, Section } from "@/components/marketing/blocks";
import { pageMetadata } from "@/lib/metadata";

export const metadata = pageMetadata({
  title: "SMS and email",
  description: "Send receipts, reminders and updates to your customers by SMS and email.",
  path: "/notifications",
});

export default function NotificationsPage() {
  return (
    <>
      <PageHero
        title="Keep your customers updated by SMS and email"
        description="Send receipts, reminders and your own messages. Buy SMS and email bundles for your business."
      />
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
              description: "Reminders and updates to your customers' phones.",
            },
            {
              icon: Mail,
              title: "Email",
              description: "Receipts and invoices in your customers' inbox.",
            },
            {
              icon: Receipt,
              title: "SMS receipts",
              description:
                "An optional SMS to your customer when their payment is confirmed. SMS confirmations use SMS credits.",
            },
            {
              icon: Coins,
              title: "SMS and email bundles",
              description: "Bought once by your business and used by your whole team.",
            },
          ]}
        />
      </Section>
      <ClosingCta />
    </>
  );
}
