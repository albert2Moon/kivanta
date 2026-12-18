import type { Metadata } from "next";

import { MessagesView } from "@/features/notifications/messages-view";

export const metadata: Metadata = { title: "Notifications" };

export default function Page() {
  return (
    <MessagesView
      title="Notifications"
      description="SMS and email sent with POST /v1/messages, with delivery status for each. A test key uses test credits and the provider's simulator."
      creditsHref="/dashboard/developer/credits"
      billingHref="/dashboard/developer/billing"
      showReceipts={false}
    />
  );
}
