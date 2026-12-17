import { notFound, redirect } from "next/navigation";

import { DashboardShell } from "@/components/layout/dashboard-shell";
import { getSession } from "@/lib/api/server";

/**
 * Kivanta Control (platform administration). Access comes only from platform
 * roles. Non-staff get a 404 (matching the API, which also hides the admin
 * surface), and every admin API call is re-authorised server-side.
 */
export default async function AdminLayout({ children }: { children: React.ReactNode }) {
  const session = await getSession();
  if (!session) redirect("/auth/login?next=/admin");
  if (session.platform.roles.length === 0) notFound();
  return (
    <DashboardShell
      section="admin"
      breadcrumbRoot="Kivanta Control"
      permissions={session.platform.permissions}
      user={session.user}
    >
      {children}
    </DashboardShell>
  );
}
