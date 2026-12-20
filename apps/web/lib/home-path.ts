import type { MeResponse } from "@kivanta/api-client";

/** Where a signed-in user's workspace is. Shared by server pages and the marketing header. */
export function homePathFor(
  session: MeResponse,
): "/admin" | "/dashboard/developer" | "/dashboard/business" | "/onboarding" {
  if (session.platform.roles.length > 0) return "/admin";
  const first = session.memberships[0];
  if (!first) return "/onboarding";
  return first.organization.kind === "business" ? "/dashboard/business" : "/dashboard/developer";
}
