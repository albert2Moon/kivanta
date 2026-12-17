import { unwrap } from "@kivanta/api-client";
import type { Route } from "next";
import { redirect } from "next/navigation";

import { KpiPending } from "@/components/kivanta/kpi-row";
import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { GettingStarted } from "@/features/organizations/getting-started";
import { VerificationBadge } from "@/features/organizations/status";
import { getActiveMembership, getSession, serverApi } from "@/lib/api/server";

export default async function DeveloperOverview() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "developer");
  if (!membership) redirect("/onboarding");
  const org = membership.organization;

  const api = await serverApi();
  const projects = unwrap(
    await api.GET("/v1/projects", { params: { query: { organization_id: org.id } } }),
  );
  const keyLists = membership.permissions.includes("api_keys.read")
    ? await Promise.all(
        projects.map(async (p) =>
          unwrap(
            await api.GET("/v1/projects/{project_id}/api-keys", {
              params: { path: { project_id: p.id } },
            }),
          ),
        ),
      )
    : [];
  const hasTestKey = keyLists.flat().some((k) => !k.revoked_at && k.environment === "sandbox");
  const firstProject = projects[0];

  return (
    <div className="grid gap-6">
      <PageHeader
        title={org.name}
        label={<TestDataLabel />}
        description="Developer organisation"
        actions={<VerificationBadge status={org.verification_status} />}
      />
      <GettingStarted
        steps={[
          { title: "Create your developer organisation", done: true },
          {
            title: "Create a project",
            done: projects.length > 0,
            action: { label: "Create project", href: "/dashboard/developer/projects" },
          },
          {
            title: "Create a test key",
            description: "Use it to call the API from your server.",
            done: hasTestKey,
            action: {
              label: "Create key",
              href: (firstProject
                ? `/dashboard/developer/projects/${firstProject.id}`
                : "/dashboard/developer/projects") as Route,
            },
          },
          {
            title: "Confirm your email",
            description: "Use the link we emailed you.",
            done: Boolean(session.user.email_verified_at),
            action: { label: "Confirm email", href: "/auth/verify-email" },
          },
          {
            title: "Verify your organisation for live access",
            description: "Document submission opens before payments launch.",
            done: org.verification_status === "verified",
          },
        ]}
      />
      <KpiPending>Payment figures appear once collections are live.</KpiPending>
    </div>
  );
}
