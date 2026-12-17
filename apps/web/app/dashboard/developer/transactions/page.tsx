import type { Metadata } from "next";

import { TransactionsView } from "@/features/payments/transactions-view";

export const metadata: Metadata = { title: "Transactions" };

export default function TransactionsPage() {
  return <TransactionsView />;
}
