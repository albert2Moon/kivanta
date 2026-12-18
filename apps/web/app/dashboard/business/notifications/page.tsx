import type { Metadata } from "next";

import { MessagesView } from "@/features/notifications/messages-view";

export const metadata: Metadata = { title: "Notifications" };

export default function Page() {
  return (
    <MessagesView
      title="Notifications"
      description="SMS receipts for your customers and messages you send them, with delivery status for each."
      creditsHref="/dashboard/business/credits"
      billingHref="/dashboard/business/billing"
      showReceipts
    />
  );
}
