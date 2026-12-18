import type { Metadata } from "next";

import { PageHeader } from "@/components/kivanta/page-header";
import { NotificationsControl } from "@/features/admin/payments-control";

export const metadata: Metadata = { title: "Notifications" };

export default function Page() {
  return (
    <div className="grid gap-6">
      <PageHeader title="Notifications" description="SMS and email delivery across the platform." />
      <NotificationsControl />
    </div>
  );
}
