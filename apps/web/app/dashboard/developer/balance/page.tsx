import type { Metadata } from "next";

import { BalanceView } from "@/features/payouts/balance-view";

export const metadata: Metadata = { title: "Balance" };

export default function Page() {
  return <BalanceView kind="developer" />;
}
