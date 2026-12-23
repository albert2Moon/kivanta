import { redirect } from "next/navigation";

import { AccountView } from "@/features/account/account-view";
import { getSession } from "@/lib/api/server";

export default async function DeveloperAccountPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  return <AccountView user={session.user} mfaRequired={session.platform.roles.length > 0} />;
}
