import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { RiskControl } from "@/features/admin/payments-control";

export const metadata: Metadata = { title: "Risk" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Risk"
        description="Payment patterns worth a look: repeated failures, prompt flooding, large payments and volume spikes."
      />
      <RiskControl />
    </div>
  );
}
