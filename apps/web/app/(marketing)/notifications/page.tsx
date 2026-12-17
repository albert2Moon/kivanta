import { Bell, Coins, Mail, MessageSquare } from "lucide-react";
import type { Metadata } from "next";

import { FeatureGrid, PageHero, Section } from "@/components/marketing/blocks";

export const metadata: Metadata = { title: "Notifications" };

export default function NotificationsPage() {
  return (
    <>
      <PageHero
        title="Email and SMS, built into your payment platform"
        description="Send receipts, reminders and your own messages. Your organization buys email and SMS credits separately and can allocate them across projects."
      />
      <Section
        title="Planned capabilities"
        description="Messaging runs independently of payments: a delayed or failed message can never block or reverse a payment."
      >
        <FeatureGrid
          columns={2}
          features={[
            {
              icon: Mail,
              title: "Email API",
              description: "Transactional email with templates and delivery status.",
              status: "planned",
            },
            {
              icon: MessageSquare,
              title: "SMS API",
              description: "SMS with per-segment accounting.",
              status: "planned",
            },
            {
              icon: Bell,
              title: "Automatic receipts",
              description: "Payment-triggered notifications configured per project or business.",
              status: "planned",
            },
            {
              icon: Coins,
              title: "Organization credits",
              description: "Separate email and SMS credit balances, allocated to projects.",
              status: "planned",
            },
          ]}
        />
      </Section>
    </>
  );
}
