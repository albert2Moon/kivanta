import { redirect } from "next/navigation";

import { AppShell } from "@/components/layout/app-shell";
import { OrgProvider } from "@/features/organizations/org-context";
import { type OrganizationKind, getActiveMembership, getSession } from "@/lib/api/server";

/**
 * Server layout for organization dashboards. Validates the session with the API
 * and selects an organization of the right kind; the API still authorizes every
 * data request independently.
 */
export async function OrgDashboardLayout({
  kind,
  children,
}: {
  kind: OrganizationKind;
  children: React.ReactNode;
}) {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, kind);
  if (!membership) redirect("/onboarding");

  const organizations = session.memberships
    .filter((m) => m.organization.kind === kind)
    .map((m) => ({ id: m.organization.id, name: m.organization.name, role: m.role }));

  return (
    <OrgProvider membership={membership}>
      <AppShell
        section={kind}
        permissions={membership.permissions}
        user={session.user}
        organizations={organizations}
        activeOrganizationId={membership.organization.id}
        // Live payments do not exist yet, so the developer workspace is always in test mode.
        environment={kind === "developer" ? "test" : undefined}
      >
        {children}
      </AppShell>
    </OrgProvider>
  );
}
