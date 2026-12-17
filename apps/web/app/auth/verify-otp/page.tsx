import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { OtpForm } from "@/features/auth/otp-form";

export const metadata: Metadata = { title: "Verify code" };

export default function VerifyOtpPage() {
  return (
    <AuthCard
      title="Enter verification code"
      description="We will send a 6-digit code to your phone."
      footer={{ text: "Back to", href: "/auth/login", label: "Sign in" }}
    >
      <OtpForm />
    </AuthCard>
  );
}
