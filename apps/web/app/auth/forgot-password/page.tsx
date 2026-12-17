import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { PendingAuthForm } from "@/features/auth/pending-auth-form";

export const metadata: Metadata = { title: "Forgot password" };

export default function ForgotPasswordPage() {
  return (
    <AuthCard
      title="Reset your password"
      description="Enter the email you registered with."
      footer={{ text: "Remembered it?", href: "/auth/login", label: "Sign in" }}
    >
      <PendingAuthForm variant="forgot-password" />
    </AuthCard>
  );
}
