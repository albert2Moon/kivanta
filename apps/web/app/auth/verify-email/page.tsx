import { MailCheck } from "lucide-react";
import type { Metadata } from "next";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { AuthCard } from "@/features/auth/auth-card";
import { getSession } from "@/lib/api/server";

export const metadata: Metadata = { title: "Verify email" };

export default async function VerifyEmailPage() {
  const session = await getSession();
  const verified = Boolean(session?.user.email_verified_at);
  return (
    <AuthCard
      title="Verify your email"
      footer={{ text: "Continue to", href: "/onboarding", label: "your account" }}
    >
      <Alert>
        <MailCheck />
        <AlertTitle>
          {verified ? "Your email is verified" : "Email verification isn't available yet"}
        </AlertTitle>
        {verified ? null : (
          <AlertDescription>
            {session ? <>{session.user.email} is recorded as unverified. </> : null}
            Verification emails start once email delivery is set up. Your account works in the
            meantime; live access will need a verified email.
          </AlertDescription>
        )}
      </Alert>
    </AuthCard>
  );
}
