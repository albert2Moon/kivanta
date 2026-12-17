import { redirect } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { MembersPanel } from "@/features/organizations/members-panel";
import { getActiveMembership, getSession } from "@/lib/api/server";

export default async function BusinessTeamPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "business");
  if (!membership) redirect("/onboarding");
  return (
    <>
      <PageHeader
        title="Team"
        description="Invite staff and choose what each person can do. Branches come next."
      />
      {membership.permissions.includes("members.read") ? (
        <MembersPanel currentUserId={session.user.id} density="comfortable" />
      ) : (
        <Alert>
          <AlertDescription>
            Your role doesn&apos;t include access to the member list.
          </AlertDescription>
        </Alert>
      )}
    </>
  );
}
