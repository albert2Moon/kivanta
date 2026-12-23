import type { Route } from "next";
import { redirect } from "next/navigation";

import { getSession, homePathFor } from "@/lib/api/server";

/** A stable link for emails: the Account page of the person's workspace. */
export default async function AccountRedirect() {
  const session = await getSession();
  if (!session) redirect("/auth/login?next=/account");
  const home = homePathFor(session);
  redirect((home === "/onboarding" ? home : `${home}/account`) as Route);
}
