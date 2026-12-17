import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { PendingAuthForm } from "@/features/auth/pending-auth-form";

export const metadata: Metadata = { title: "Set a new password" };

export default function ResetPasswordPage() {
  return (
    <AuthCard
      title="Set a new password"
      footer={{ text: "Back to", href: "/auth/login", label: "Sign in" }}
    >
      <PendingAuthForm variant="reset-password" />
    </AuthCard>
  );
}
