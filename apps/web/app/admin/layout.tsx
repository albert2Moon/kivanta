import { notFound, redirect } from "next/navigation";

import { AppShell } from "@/components/layout/app-shell";
import { getSession } from "@/lib/api/server";

/**
 * Platform administration. Separate from organization dashboards: access comes
 * only from platform roles. Non-staff get a 404 (matching the API, which also
 * hides the admin surface), and every admin API call is re-authorized server-side.
 */
export default async function AdminLayout({ children }: { children: React.ReactNode }) {
  const session = await getSession();
  if (!session) redirect("/auth/login?next=/admin");
  if (session.platform.roles.length === 0) notFound();
  return (
    <AppShell
      section="admin"
      permissions={session.platform.permissions}
      user={session.user}
      badge="Admin"
    >
      {children}
    </AppShell>
  );
}
