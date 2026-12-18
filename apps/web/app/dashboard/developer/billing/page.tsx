import type { Metadata } from "next";

import { BillingView } from "@/features/billing/billing-view";

export const metadata: Metadata = { title: "Billing" };

export default function Page() {
  return <BillingView settingsHref="/dashboard/developer/verification" />;
}
