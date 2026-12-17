import type { Metadata } from "next";

import { BusinessTransactionsView } from "@/features/business-payments/transactions-view";

export const metadata: Metadata = { title: "Transactions" };

export default function Page() {
  return <BusinessTransactionsView />;
}
