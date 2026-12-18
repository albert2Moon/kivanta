import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { TransactionsControl } from "@/features/admin/payments-control";

export const metadata: Metadata = { title: "Transactions" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Transactions"
        description="Every payment on the platform, with its status history. Check now asks the provider again; only the provider decides the outcome."
      />
      <TransactionsControl />
    </div>
  );
}
