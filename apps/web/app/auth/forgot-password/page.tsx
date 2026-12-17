import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { ForgotPasswordForm } from "@/features/auth/forgot-password-form";

export const metadata: Metadata = { title: "Forgot password" };

export default function ForgotPasswordPage() {
  return (
    <AuthCard
      title="Reset your password"
      description="Enter the email you signed up with and we'll send you a link."
      footer={{ text: "Remembered it?", href: "/auth/login", label: "Sign in" }}
    >
      <ForgotPasswordForm />
    </AuthCard>
  );
}
