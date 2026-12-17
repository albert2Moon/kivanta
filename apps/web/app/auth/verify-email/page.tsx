import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { VerifyEmailPanel } from "@/features/auth/verify-email-panel";
import { getSession } from "@/lib/api/server";

export const metadata: Metadata = { title: "Confirm your email" };

export default async function VerifyEmailPage({
  searchParams,
}: {
  searchParams: Promise<{ token?: string }>;
}) {
  const { token } = await searchParams;
  const session = await getSession();
  return (
    <AuthCard
      title="Confirm your email"
      description="Confirming your email keeps your account secure and is needed for live access."
      footer={
        session
          ? { text: "Continue to", href: "/onboarding", label: "your account" }
          : { text: "Back to", href: "/auth/login", label: "Sign in" }
      }
    >
      <VerifyEmailPanel
        token={token ?? null}
        signedIn={Boolean(session)}
        email={session?.user.email}
        verified={Boolean(session?.user.email_verified_at)}
      />
    </AuthCard>
  );
}
