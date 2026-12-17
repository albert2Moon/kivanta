import { NextResponse, type NextRequest } from "next/server";

import { isSameOrigin } from "@/lib/bff";
import { ACTIVE_ORG_COOKIE } from "@/lib/constants";
import { isProduction } from "@/lib/env";

/**
 * Stores which organization the dashboard shows. A UI preference only: the API
 * verifies membership on every request, so an arbitrary value grants nothing.
 */
export async function POST(request: NextRequest) {
  if (!isSameOrigin(request)) {
    return NextResponse.json(
      { error: { code: "forbidden", message: "cross-origin request rejected" } },
      { status: 403 },
    );
  }
  const body = (await request.json().catch(() => null)) as { organization_id?: unknown } | null;
  const id = typeof body?.organization_id === "string" ? body.organization_id : "";
  if (!/^[0-9a-f-]{36}$/i.test(id)) {
    return NextResponse.json(
      { error: { code: "validation_failed", message: "organization_id must be a UUID" } },
      { status: 422 },
    );
  }
  const response = new NextResponse(null, { status: 204 });
  response.cookies.set({
    name: ACTIVE_ORG_COOKIE,
    value: id,
    httpOnly: true,
    secure: isProduction,
    sameSite: "lax",
    path: "/",
    maxAge: 60 * 60 * 24 * 365,
  });
  return response;
}
