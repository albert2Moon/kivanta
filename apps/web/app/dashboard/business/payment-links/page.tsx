import type { Metadata } from "next";

import { PaymentLinksView } from "@/features/business-payments/links-view";

export const metadata: Metadata = { title: "Payment links" };

export default function Page() {
  return <PaymentLinksView />;
}
