import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { WebhooksControl } from "@/features/admin/payments-control";

export const metadata: Metadata = { title: "Webhooks" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader title="Webhooks" description="Webhook delivery across the platform." />
      <WebhooksControl />
    </div>
  );
}
