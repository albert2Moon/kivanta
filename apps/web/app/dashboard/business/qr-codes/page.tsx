import type { Metadata } from "next";

import { QrCodesView } from "@/features/business-payments/qr-codes-view";

export const metadata: Metadata = { title: "QR codes" };

export default function Page() {
  return <QrCodesView />;
}
