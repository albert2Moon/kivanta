import type { NextRequest } from "next/server";

import { forwardAuth } from "@/lib/auth-route";
import { ACTIVE_ORG_COOKIE, SESSION_COOKIE } from "@/lib/constants";

/** On success the API has signed the user out everywhere, so clear this browser's cookies too. */
export async function POST(request: NextRequest) {
  const response = await forwardAuth(request, "/v1/auth/password-reset/confirm");
  if (response.status === 204) {
    response.cookies.delete(SESSION_COOKIE);
    response.cookies.delete(ACTIVE_ORG_COOKIE);
  }
  return response;
}
