import { unwrap } from "@kivanta/api-client";
import { redirect } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { RotationGuidance } from "@/features/projects/api-keys-panel";
import { AllApiKeysTable } from "@/features/projects/tables";
import { getActiveMembership, getSession, serverApi } from "@/lib/api/server";

export default async function ApiKeysPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "developer");
  if (!membership) redirect("/onboarding");

  const api = await serverApi();
  const projects = unwrap(
    await api.GET("/v1/projects", {
      params: { query: { organization_id: membership.organization.id } },
    }),
  );
  const keys = (
    await Promise.all(
      projects.map(async (p) =>
        unwrap(
          await api.GET("/v1/projects/{project_id}/api-keys", {
            params: { path: { project_id: p.id } },
          }),
        ).map((k) => ({
          ...k,
          project: { id: p.id, name: p.name, status: p.status },
        })),
      ),
    )
  ).flat();

  return (
    <>
      <PageHeader
        title="API keys"
        label={<TestDataLabel />}
        description="Every secret key across your projects. Create and revoke keys from each project's page."
      />
      <div className="grid gap-6">
        <AllApiKeysTable keys={keys} />
        <RotationGuidance />
      </div>
    </>
  );
}
