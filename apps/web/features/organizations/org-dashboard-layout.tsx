import { redirect } from "next/navigation";

import { DashboardShell } from "@/components/layout/dashboard-shell";
import { publicEnv } from "@/lib/public-env";
import { OrgProvider } from "@/features/organizations/org-context";
import { type OrganizationKind, getActiveMembership, getSession } from "@/lib/api/server";

/**
 * Server layout for organisation dashboards. Validates the session with the API
 * and selects an organisation of the right kind; the API still authorises every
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
      <DashboardShell
        section={kind}
        breadcrumbRoot={membership.organization.name}
        permissions={membership.permissions}
        user={session.user}
        organizations={organizations}
        activeOrganizationId={membership.organization.id}
        // Live payments do not exist yet, so the developer workspace is always in test mode.
        environment={kind === "developer" ? "test" : undefined}
        headerAside={
          kind === "developer" ? (
            <a
              href={publicEnv.apiDocsUrl}
              className="text-ui font-medium text-primary underline-offset-4 hover:underline"
            >
              API reference
            </a>
          ) : undefined
        }
      >
        {children}
      </DashboardShell>
    </OrgProvider>
  );
}
