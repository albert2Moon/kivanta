import "server-only";

import { createKivantaClient, type MeResponse, type MembershipSummary } from "@kivanta/api-client";
import { cookies } from "next/headers";
import { cache } from "react";

import { ACTIVE_ORG_COOKIE, SESSION_COOKIE } from "@/lib/constants";
import { env } from "@/lib/env";

/** API client for Server Components and Route Handlers, authenticated with the
 * caller's session cookie. The token never reaches browser JavaScript. */
export async function serverApi() {
  const token = (await cookies()).get(SESSION_COOKIE)?.value;
  return createKivantaClient({
    baseUrl: env.KIVANTA_API_URL,
    headers: token ? { Authorization: `Bearer ${token}` } : {},
    fetch: (request) => fetch(request, { cache: "no-store" }),
  });
}

/** The signed-in user (or null), memoised per request. */
export const getSession = cache(async (): Promise<MeResponse | null> => {
  const jar = await cookies();
  if (!jar.get(SESSION_COOKIE)) return null;
  const api = await serverApi();
  const { data, response } = await api.GET("/v1/me");
  if (response.status === 401) return null;
  if (!data) throw new Error(`Failed to load session (HTTP ${response.status})`);
  return data.data;
});

export type OrganizationKind = MembershipSummary["organization"]["kind"];

/** Picks the dashboard's organization: the preferred cookie if it is a valid
 * membership of the requested kind, otherwise the first such membership. */
export async function getActiveMembership(
  session: MeResponse,
  kind: OrganizationKind,
): Promise<MembershipSummary | null> {
  const preferred = (await cookies()).get(ACTIVE_ORG_COOKIE)?.value;
  const candidates = session.memberships.filter((m) => m.organization.kind === kind);
  return candidates.find((m) => m.organization.id === preferred) ?? candidates[0] ?? null;
}

/** Where a signed-in user belongs right now. */
export function homePathFor(
  session: MeResponse,
): "/dashboard/developer" | "/dashboard/business" | "/onboarding" {
  const first = session.memberships[0];
  if (!first) return "/onboarding";
  return first.organization.kind === "business" ? "/dashboard/business" : "/dashboard/developer";
}
