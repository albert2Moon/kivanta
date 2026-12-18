import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { PayoutsControl } from "@/features/admin/payouts-control";

export const metadata: Metadata = { title: "Payouts" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Payouts"
        description="Money Kivanta holds for businesses and developer projects, and every payout to their MTN MoMo and Airtel Money numbers."
      />
      <PayoutsControl />
    </div>
  );
}
