import { ShieldCheck } from "lucide-react";
import { redirect } from "next/navigation";

import { KpiPending } from "@/components/kivanta/kpi-row";
import { PageHeader } from "@/components/kivanta/page-header";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { GettingStarted } from "@/features/organizations/getting-started";
import { VerificationBadge } from "@/features/organizations/status";
import { getActiveMembership, getSession } from "@/lib/api/server";

export default async function BusinessOverview() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "business");
  if (!membership) redirect("/onboarding");
  const org = membership.organization;

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Home"
        description={org.name}
        actions={
          <>
            <VerificationBadge status={org.verification_status} />
            <Button disabled title="Payment links are not available yet">
              Create payment link
            </Button>
          </>
        }
      />
      {org.verification_status !== "verified" ? (
        <Alert>
          <ShieldCheck />
          <AlertTitle>Your business needs to be verified before it can receive payments</AlertTitle>
          <AlertDescription>
            {org.verification_status === "pending"
              ? "We're reviewing your details."
              : "Document submission opens before payments launch."}{" "}
            Every business is checked by the Kivanta team; nothing is approved automatically.
          </AlertDescription>
        </Alert>
      ) : null}
      <GettingStarted
        steps={[
          { title: "Set up your business profile", done: true },
          {
            title: "Confirm your email",
            description: "Use the link we emailed you.",
            done: Boolean(session.user.email_verified_at),
            action: { label: "Confirm email", href: "/auth/verify-email" },
          },
          {
            title: "Check your team",
            description: "See who has access to this business.",
            done: false,
            action: { label: "View team", href: "/dashboard/business/team" },
          },
          {
            title: "Verify your business",
            description: "Upload your registration documents for review.",
            done: org.verification_status === "verified",
            action: { label: "Start verification", href: "/dashboard/business/verification" },
          },
          {
            title: "Create your first payment link",
            description: "Available when payments launch.",
            done: false,
          },
        ]}
      />
      <KpiPending>Payment figures appear once you can receive payments.</KpiPending>
    </div>
  );
}
