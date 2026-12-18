import { redirect } from "next/navigation";

import { stepFor } from "@/features/onboarding/steps";
import { getSession, homePathFor } from "@/lib/api/server";

/** Routes the user to wherever they belong: their dashboard, or their saved step. */
export default async function OnboardingIndex() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  // Staff without an organisation have nothing to onboard.
  if (session.platform.roles.length > 0 && session.memberships.length === 0) {
    redirect(homePathFor(session));
  }
  const record = session.onboarding;
  if (record?.status === "in_progress") {
    redirect(stepFor(record.account_type, record.current_step).href);
  }
  if (session.memberships.length > 0) redirect(homePathFor(session));
  redirect("/onboarding/account-type");
}
