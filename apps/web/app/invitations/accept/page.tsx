import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { AcceptInvitation } from "@/features/invitations/accept-invitation";
import { getSession } from "@/lib/api/server";

export const metadata: Metadata = { title: "Join your team" };

export default async function AcceptInvitationPage({
  searchParams,
}: {
  searchParams: Promise<{ token?: string }>;
}) {
  const { token } = await searchParams;
  const session = await getSession();
  return (
    <AuthCard title="Join your team">
      <AcceptInvitation token={token ?? null} signedInEmail={session?.user.email ?? null} />
    </AuthCard>
  );
}
