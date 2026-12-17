import { redirect } from "next/navigation";

import { getSession, homePathFor } from "@/lib/api/server";

export default async function DashboardIndex() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  redirect(homePathFor(session));
}
