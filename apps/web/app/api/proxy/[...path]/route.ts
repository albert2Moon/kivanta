import { NextResponse, type NextRequest } from "next/server";

import { forwardedHeaders, isSameOrigin } from "@/lib/bff";
import { SESSION_COOKIE } from "@/lib/constants";
import { env } from "@/lib/env";

/**
 * Same-origin proxy from the browser to the Rust API (backend-for-frontend).
 *
 * - Attaches the HttpOnly session cookie as a bearer token server-side.
 * - Only forwards `/v1/...` resource routes; authentication goes through
 *   `/api/auth/*` so tokens are never returned to the browser.
 * - Contains no business logic: authorization is enforced entirely by the API.
 */
const BLOCKED_PREFIXES = ["v1/auth/", "v1/credentials/"];
const FORWARDED_RESPONSE_HEADERS = [
  "content-type",
  "content-disposition",
  "cache-control",
  "x-request-id",
  "retry-after",
];

async function handle(request: NextRequest, { params }: { params: Promise<{ path: string[] }> }) {
  const { path } = await params;
  const joined = path.join("/");
  if (!joined.startsWith("v1/") || BLOCKED_PREFIXES.some((p) => joined.startsWith(p))) {
    return NextResponse.json(
      { error: { code: "not_found", message: "route not found" } },
      { status: 404 },
    );
  }
  if (request.method !== "GET" && request.method !== "HEAD" && !isSameOrigin(request)) {
    return NextResponse.json(
      { error: { code: "forbidden", message: "cross-origin request rejected" } },
      { status: 403 },
    );
  }

  const token = request.cookies.get(SESSION_COOKIE)?.value;
  const headers: Record<string, string> = forwardedHeaders(request);
  if (token) headers.authorization = `Bearer ${token}`;
  const contentType = request.headers.get("content-type");
  if (contentType) headers["content-type"] = contentType;

  const url = new URL(`/${joined}`, env.KIVANTA_API_URL);
  url.search = request.nextUrl.search;

  let upstream: Response;
  try {
    upstream = await fetch(url, {
      method: request.method,
      headers,
      // Raw bytes: uploads (multipart) must pass through unchanged.
      body: ["GET", "HEAD"].includes(request.method) ? undefined : await request.arrayBuffer(),
      cache: "no-store",
      redirect: "manual",
    });
  } catch {
    return NextResponse.json(
      { error: { code: "upstream_unavailable", message: "The Kivanta API is unreachable" } },
      { status: 502 },
    );
  }

  const responseHeaders = new Headers();
  for (const name of FORWARDED_RESPONSE_HEADERS) {
    const value = upstream.headers.get(name);
    if (value) responseHeaders.set(name, value);
  }
  return new NextResponse(upstream.status === 204 ? null : upstream.body, {
    status: upstream.status,
    headers: responseHeaders,
  });
}

export { handle as DELETE, handle as GET, handle as PATCH, handle as POST, handle as PUT };
