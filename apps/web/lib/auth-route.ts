import "server-only";

import { NextResponse, type NextRequest } from "next/server";

import { forwardedHeaders, isSameOrigin, sessionCookie } from "@/lib/bff";
import { env } from "@/lib/env";

interface AuthSessionBody {
  data: { token: string; expires_at: string; user: unknown };
}

/**
 * Forwards a login/register request to the API and stores the returned session
 * token in an HttpOnly cookie. The token is stripped from the browser response.
 */
export async function exchangeForSession(
  request: NextRequest,
  apiPath: "/v1/auth/login" | "/v1/auth/register",
) {
  if (!isSameOrigin(request)) {
    return NextResponse.json(
      { error: { code: "forbidden", message: "cross-origin request rejected" } },
      { status: 403 },
    );
  }
  let upstream: Response;
  try {
    upstream = await fetch(new URL(apiPath, env.KIVANTA_API_URL), {
      method: "POST",
      headers: { "content-type": "application/json", ...forwardedHeaders(request) },
      body: await request.text(),
      cache: "no-store",
    });
  } catch {
    return NextResponse.json(
      { error: { code: "upstream_unavailable", message: "The Kivanta API is unreachable" } },
      { status: 502 },
    );
  }
  const body = (await upstream.json().catch(() => null)) as
    AuthSessionBody | Record<string, unknown> | null;
  if (!upstream.ok || !body || !("data" in body)) {
    return NextResponse.json(
      body ?? { error: { code: "unknown_error", message: "Request failed" } },
      {
        status: upstream.status,
      },
    );
  }
  const session = (body as AuthSessionBody).data;
  const response = NextResponse.json({ data: { user: session.user } }, { status: upstream.status });
  response.cookies.set(sessionCookie(session.token, session.expires_at));
  return response;
}
