import { redirect } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { MembersPanel } from "@/features/organizations/members-panel";
import { getActiveMembership, getSession } from "@/lib/api/server";

export default async function DeveloperTeamPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "developer");
  if (!membership) redirect("/onboarding");
  return (
    <>
      <PageHeader
        title="Team"
        label={<TestDataLabel />}
        description="Invite developers and colleagues, and choose what each person can do."
      />
      {membership.permissions.includes("members.read") ? (
        <MembersPanel currentUserId={session.user.id} />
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
