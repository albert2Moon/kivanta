import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { TemplatesControl } from "@/features/admin/templates-control";

export const metadata: Metadata = { title: "Message templates" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Message templates"
        description="Kivanta's default SMS and email templates, which every organisation can use, and the templates organisations write on plans that include them. Every change is audited."
      />
      <TemplatesControl />
    </div>
  );
}
