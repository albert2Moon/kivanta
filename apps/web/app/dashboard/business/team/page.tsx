import { unwrap } from "@kivanta/api-client";
import { redirect } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { MembersTable } from "@/features/organizations/tables";
import { getActiveMembership, getSession, serverApi } from "@/lib/api/server";

export default async function TeamPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "business");
  if (!membership) redirect("/onboarding");
  if (!membership.permissions.includes("members.read")) {
    return (
      <>
        <PageHeader title="Team" />
        <Alert>
          <AlertDescription>
            Your role doesn&apos;t include access to the member list.
          </AlertDescription>
        </Alert>
      </>
    );
  }
  const api = await serverApi();
  const members = unwrap(
    await api.GET("/v1/organizations/{organization_id}/members", {
      params: { path: { organization_id: membership.organization.id } },
    }),
  );
  return (
    <>
      <PageHeader
        title="Team"
        description="People with access to this business and their roles. Inviting people and branches come next."
      />
      <MembersTable members={members} density="comfortable" />
    </>
  );
}
