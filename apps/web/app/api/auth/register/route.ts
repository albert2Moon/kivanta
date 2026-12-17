import type { NextRequest } from "next/server";

import { exchangeForSession } from "@/lib/auth-route";

export function POST(request: NextRequest) {
  return exchangeForSession(request, "/v1/auth/register");
}
