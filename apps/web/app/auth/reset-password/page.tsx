import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { ResetPasswordForm } from "@/features/auth/reset-password-form";

export const metadata: Metadata = { title: "Choose a new password" };

export default async function ResetPasswordPage({
  searchParams,
}: {
  searchParams: Promise<{ token?: string }>;
}) {
  const { token } = await searchParams;
  return (
    <AuthCard
      title="Choose a new password"
      footer={{ text: "Back to", href: "/auth/login", label: "Sign in" }}
    >
      <ResetPasswordForm token={token ?? null} />
    </AuthCard>
  );
}
