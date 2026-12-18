import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { ReconciliationControl } from "@/features/admin/payouts-control";

export const metadata: Metadata = { title: "Reconciliation" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Reconciliation"
        description="Each day's check of the ledger against itself and against MTN and Airtel. A mismatch pauses that environment's payouts."
      />
      <ReconciliationControl />
    </div>
  );
}
