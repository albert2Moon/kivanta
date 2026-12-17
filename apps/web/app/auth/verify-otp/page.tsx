import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { PendingAuthForm } from "@/features/auth/pending-auth-form";

export const metadata: Metadata = { title: "Verify code" };

export default function VerifyOtpPage() {
  return (
    <AuthCard
      title="Enter verification code"
      description="We will send a 6-digit code to your phone."
      footer={{ text: "Back to", href: "/auth/login", label: "Sign in" }}
    >
      <PendingAuthForm variant="verify-otp" />
    </AuthCard>
  );
}
