import type { Metadata } from "next";

import { AuthCard } from "@/features/auth/auth-card";
import { JoinStaff } from "@/features/invitations/join-staff";
import { getOptionalSession } from "@/lib/api/server";

export const metadata: Metadata = { title: "Join the Kivanta team" };

export default async function JoinStaffPage({
  searchParams,
}: {
  searchParams: Promise<{ token?: string }>;
}) {
  const { token } = await searchParams;
  const session = await getOptionalSession();
  return (
    <AuthCard title="Join the Kivanta team" description="Set up your access to Kivanta Control.">
      <JoinStaff token={token ?? null} signedInEmail={session?.user.email ?? null} />
    </AuthCard>
  );
}
