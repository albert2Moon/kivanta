import { Callout } from "@kivanta/ui";
import { MailCheck } from "lucide-react";
import type { Metadata } from "next";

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
      {verified ? (
        <Callout icon={<MailCheck />} title="Your email is verified" />
      ) : (
        <Callout
          tone="neutral"
          icon={<MailCheck />}
          title="Email verification is not available yet"
        >
          {session ? <>Your email ({session.user.email}) is recorded as unverified. </> : null}
          Verification emails will be sent once email delivery is integrated. Your account works in
          the meantime; live access will require a verified email.
        </Callout>
      )}
    </AuthCard>
  );
}
