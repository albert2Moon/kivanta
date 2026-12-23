import { Providers } from "@/components/providers/providers";
import { unwrap } from "@kivanta/api-client";
import { notFound, redirect } from "next/navigation";

import { DashboardShell } from "@/components/layout/dashboard-shell";
import { MfaSetup } from "@/features/account/mfa-setup";
import { StaffProvider } from "@/features/admin/staff-context";
import { getSession, serverApi } from "@/lib/api/server";

/**
 * Kivanta Control (platform administration). Access comes only from platform
 * roles. Non-staff get a 404 (matching the API, which also hides the admin
 * surface), and every admin API call is re-authorised server-side.
 */
export default async function AdminLayout({ children }: { children: React.ReactNode }) {
  const session = await getSession();
  if (!session) redirect("/auth/login?next=/admin");
  if (session.platform.roles.length === 0) notFound();
  // The API refuses Control to staff without two-factor sign-in; set it up first.
  if (!session.user.mfa_enabled)
    return (
      <Providers>
        <DashboardShell
          section="admin"
          breadcrumbRoot="Control"
          permissions={[]}
          user={session.user}
          badges={{}}
        >
          <MfaSetup />
        </DashboardShell>
      </Providers>
    );

  const api = await serverApi();
  const waiting = session.platform.permissions.includes("platform.organizations.read")
    ? unwrap(await api.GET("/v1/admin/verifications", { params: { query: { status: "waiting" } } }))
        .length
    : 0;
  const openMessages = session.platform.permissions.includes("platform.users.read")
    ? unwrap(await api.GET("/v1/admin/contact-requests/open-count")).open
    : 0;
  const unassignedCases = session.platform.permissions.includes("platform.organizations.read")
    ? unwrap(await api.GET("/v1/admin/cases", { params: { query: { assignee: "unassigned" } } }))
        .unassigned
    : 0;
  const badges: Record<string, number> = {};
  if (unassignedCases > 0) badges["/admin/cases"] = unassignedCases;
  if (waiting > 0) badges["/admin/verification"] = waiting;
  if (openMessages > 0) badges["/admin/contact-requests"] = openMessages;
  // Kampala time, for staff working the queue.
  const updated = new Intl.DateTimeFormat("en-GB", {
    hour: "2-digit",
    minute: "2-digit",
    timeZone: "Africa/Kampala",
  }).format(new Date());

  return (
    <Providers>
      <DashboardShell
        section="admin"
        breadcrumbRoot="Control"
        permissions={session.platform.permissions}
        user={session.user}
        badges={badges}
        headerAside={
          <span className="amount text-ui text-muted-foreground">Updated {updated} EAT</span>
        }
      >
        <StaffProvider
          value={{ userId: session.user.id, permissions: session.platform.permissions }}
        >
          {children}
        </StaffProvider>
      </DashboardShell>
    </Providers>
  );
}
