import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { ControlBilling } from "@/features/billing/billing-view";

export const metadata: Metadata = { title: "Billing" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Billing"
        description="Plans, subscriptions and Kivanta's monthly invoices. Only verified organisations are invoiced."
      />
      <ControlBilling />
    </div>
  );
}
