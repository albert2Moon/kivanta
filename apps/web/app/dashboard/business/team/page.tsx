import { unwrap } from "@kivanta/api-client";
import { Callout, PageHeader } from "@kivanta/ui";
import { redirect } from "next/navigation";

import { MembersTable } from "@/features/organizations/settings-view";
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
        <Callout tone="neutral">Your role does not include access to the member list.</Callout>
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
        description="People with access to this business and their roles. Branch management will follow."
      />
      <MembersTable members={members} density="comfortable" />
    </>
  );
}
