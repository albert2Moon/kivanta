import { redirect } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { BranchesPanel } from "@/features/organizations/branches-panel";
import { getActiveMembership, getSession } from "@/lib/api/server";

export default async function BusinessBranchesPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "business");
  if (!membership) redirect("/onboarding");
  return (
    <>
      <PageHeader
        title="Branches"
        description="The shops, outlets and offices where your business takes payments."
      />
      <BranchesPanel />
    </>
  );
}
