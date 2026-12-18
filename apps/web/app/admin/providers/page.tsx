import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { ProvidersControl } from "@/features/admin/payments-control";

export const metadata: Metadata = { title: "Providers" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Providers"
        description="Mobile money, SMS and email connections, and how each payment provider is performing."
      />
      <ProvidersControl />
    </div>
  );
}
