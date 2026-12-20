import { NextResponse, type NextRequest } from "next/server";

import { exchangeForSession } from "@/lib/auth-route";
import { MFA_COOKIE } from "@/lib/constants";

/** Second sign-in step: the code from the authenticator app (or a recovery code). */
export function POST(request: NextRequest) {
  const challenge = request.cookies.get(MFA_COOKIE)?.value;
  if (!challenge)
    return NextResponse.json(
      {
        error: {
          code: "precondition_failed",
          message: "This sign-in has expired; enter your password again.",
        },
      },
      { status: 409 },
    );
  return exchangeForSession(request, "/v1/auth/login/mfa", (text) => {
    let code: unknown = "";
    try {
      code = (JSON.parse(text || "{}") as { code?: unknown }).code;
    } catch {
      // Treated as an empty code: the API answers with a validation error.
    }
    return JSON.stringify({ challenge, code: typeof code === "string" ? code : "" });
  });
}
