import { redirect } from "next/navigation";

import { AccountView } from "@/features/account/account-view";
import { getSession } from "@/lib/api/server";

export default async function ControlAccountPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login?next=/admin/account");
  // Staff must keep two-factor on, so it can't be turned off here.
  return <AccountView user={session.user} mfaRequired />;
}
