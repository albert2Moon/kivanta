import { redirect } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { VerificationPanel } from "@/features/verification/verification-panel";
import { getActiveMembership, getSession } from "@/lib/api/server";

export default async function VerificationPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "business");
  if (!membership) redirect("/onboarding");
  return (
    <>
      <PageHeader
        title="Verification"
        description="Verify your business so it can receive payments."
      />
      <VerificationPanel />
    </>
  );
}
