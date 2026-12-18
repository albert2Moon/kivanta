import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { CreditsControl } from "@/features/admin/payments-control";

export const metadata: Metadata = { title: "Credits" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader title="Credits" description="Credit bundles, purchases and consumption." />
      <CreditsControl />
    </div>
  );
}
