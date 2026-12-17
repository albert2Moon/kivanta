import type { Metadata } from "next";

import { RequestPaymentView } from "@/features/business-payments/request-payment";

export const metadata: Metadata = { title: "Request a payment" };

export default function Page() {
  return <RequestPaymentView />;
}
