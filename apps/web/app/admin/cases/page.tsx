import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { CasesControl } from "@/features/admin/casework";

export const metadata: Metadata = { title: "Cases" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Cases"
        description="Complaints and disputes from payers and businesses. Urgent and oldest first."
      />
      <CasesControl />
    </div>
  );
}
