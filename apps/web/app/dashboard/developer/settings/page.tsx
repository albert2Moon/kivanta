import { redirect } from "next/navigation";

import { OrganizationSettings } from "@/features/organizations/settings-view";
import { getActiveMembership, getSession } from "@/lib/api/server";

export default async function DeveloperSettingsPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "developer");
  if (!membership) redirect("/onboarding");
  return (
    <OrganizationSettings
      membership={membership}
      ownMfaEnabled={session.user.mfa_enabled}
      title="Settings"
    />
  );
}
