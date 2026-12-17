import { NextResponse, type NextRequest } from "next/server";

import { isSameOrigin } from "@/lib/bff";
import { ACTIVE_ORG_COOKIE, SESSION_COOKIE } from "@/lib/constants";
import { env } from "@/lib/env";

export async function POST(request: NextRequest) {
  if (!isSameOrigin(request)) {
    return NextResponse.json(
      { error: { code: "forbidden", message: "cross-origin request rejected" } },
      { status: 403 },
    );
  }
  const token = request.cookies.get(SESSION_COOKIE)?.value;
  if (token) {
    // Best effort: the cookie is cleared even if the API is unreachable.
    await fetch(new URL("/v1/auth/logout", env.KIVANTA_API_URL), {
      method: "POST",
      headers: { authorization: `Bearer ${token}` },
      cache: "no-store",
    }).catch(() => undefined);
  }
  const response = new NextResponse(null, { status: 204 });
  response.cookies.delete(SESSION_COOKIE);
  response.cookies.delete(ACTIVE_ORG_COOKIE);
  return response;
}
