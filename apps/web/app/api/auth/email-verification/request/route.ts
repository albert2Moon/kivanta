import type { NextRequest } from "next/server";

import { forwardAuth } from "@/lib/auth-route";

export function POST(request: NextRequest) {
  return forwardAuth(request, "/v1/auth/email-verification/request", { withSession: true });
}
