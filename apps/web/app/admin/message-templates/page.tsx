import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { TemplatesControl } from "@/features/admin/templates-control";

export const metadata: Metadata = { title: "Message templates" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Message templates"
        description="SMS and email templates saved by organisations. Edit or remove misleading text; every change is audited."
      />
      <TemplatesControl />
    </div>
  );
}
