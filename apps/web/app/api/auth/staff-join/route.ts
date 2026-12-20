import type { NextRequest } from "next/server";

import { exchangeForSession } from "@/lib/auth-route";

/** Creates a staff account from an invitation and signs in (HttpOnly cookie). */
export function POST(request: NextRequest) {
  return exchangeForSession(request, "/v1/staff-invitations/join");
}
