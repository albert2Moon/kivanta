import "server-only";

import type { NextRequest } from "next/server";

import { SESSION_COOKIE } from "@/lib/constants";
import { isProduction } from "@/lib/env";

/**
 * CSRF defence for state-changing BFF requests: the Origin header must match the
 * host serving the app. Combined with SameSite=Lax cookies this blocks cross-site
 * form posts and fetches.
 */
export function isSameOrigin(request: NextRequest): boolean {
  const origin = request.headers.get("origin");
  if (!origin) return false;
  try {
    return new URL(origin).host === request.headers.get("host");
  } catch {
    return false;
  }
}

/** Headers forwarded to the API so it can audit and rate-limit the real client. */
export function forwardedHeaders(request: NextRequest): Record<string, string> {
  const headers: Record<string, string> = {};
  const forwarded = request.headers.get("x-forwarded-for");
  const userAgent = request.headers.get("user-agent");
  const requestId = request.headers.get("x-request-id");
  if (forwarded) headers["x-forwarded-for"] = forwarded;
  if (userAgent) headers["user-agent"] = userAgent;
  if (requestId) headers["x-request-id"] = requestId;
  return headers;
}

export function sessionCookie(token: string, expiresAt: string) {
  return {
    name: SESSION_COOKIE,
    value: token,
    httpOnly: true,
    secure: isProduction,
    sameSite: "lax" as const,
    path: "/",
    expires: new Date(expiresAt),
  };
}
