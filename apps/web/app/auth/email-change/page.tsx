import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { EmailChangePanel } from "@/features/auth/email-change-panel";

export const metadata: Metadata = { title: "Change your sign-in email" };

export default async function EmailChangePage({
  searchParams,
}: {
  searchParams: Promise<{ token?: string; action?: string }>;
}) {
  const { token, action } = await searchParams;
  return (
    <AuthCard
      title={action === "cancel" ? "Cancel the email change" : "Confirm the email change"}
      description="Your sign-in email changes only once both the current and the new address confirm."
      footer={{ text: "Back to", href: "/auth/login", label: "Sign in" }}
    >
      <EmailChangePanel token={token ?? null} cancel={action === "cancel"} />
    </AuthCard>
  );
}
