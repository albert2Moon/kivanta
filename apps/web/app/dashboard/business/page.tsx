import { unwrap } from "@kivanta/api-client";
import { ShieldCheck } from "lucide-react";
import Link from "next/link";
import { redirect } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { PaymentKpis } from "@/features/business-payments/transactions-view";
import { MfaRecommendation } from "@/features/account/mfa-recommendation";
import { GettingStarted } from "@/features/organizations/getting-started";
import { VerificationBadge } from "@/features/organizations/status";
import { getActiveMembership, getSession, serverApi } from "@/lib/api/server";

export default async function BusinessOverview() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "business");
  if (!membership) redirect("/onboarding");
  const org = membership.organization;
  const api = await serverApi();
  const branches = await api
    .GET("/v1/organizations/{organization_id}/branches", {
      params: { path: { organization_id: org.id } },
    })
    .then(unwrap)
    .catch(() => null);
  const hasBranch = Boolean(branches?.some((b) => b.status === "active"));
  // Team step: done once someone else has joined or has a pending invitation.
  const orgPath = { params: { path: { organization_id: org.id } } };
  const [members, invitations] = await Promise.all([
    api
      .GET("/v1/organizations/{organization_id}/members", orgPath)
      .then(unwrap)
      .catch(() => null),
    api
      .GET("/v1/organizations/{organization_id}/invitations", orgPath)
      .then(unwrap)
      .catch(() => null),
  ]);
  const links = await api
    .GET("/v1/organizations/{organization_id}/payment-links", orgPath)
    .then(unwrap)
    .catch(() => null);
  const hasLink = Boolean(links?.some((l) => l.purpose === "link"));
  const teamChecked =
    (members?.length ?? 0) > 1 || Boolean(invitations?.some((i) => i.state === "pending"));

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Home"
        description={org.name}
        actions={
          <>
            <VerificationBadge status={org.verification_status} />
            <Button render={<Link href="/dashboard/business/payment-links" />} nativeButton={false}>
              Create payment link
            </Button>
          </>
        }
      />
      {session.user.mfa_enabled ? null : (
        <MfaRecommendation accountHref="/dashboard/business/account" />
      )}
      {org.verification_status !== "verified" ? (
        <Alert>
          <ShieldCheck />
          <AlertTitle>
            Your business needs to be verified before it can receive real payments
          </AlertTitle>
          <AlertDescription>
            {org.verification_status === "pending"
              ? "We're reviewing your details. Until then, payments run in test mode."
              : "Until then, payments run in test mode and no real money moves."}{" "}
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
            title: "Add your first branch",
            description: "List the shops or outlets where you take payments.",
            done: hasBranch,
            action: { label: "Add branch", href: "/dashboard/business/branches" },
          },
          {
            title: "Invite your team",
            description: "Invite the people who help run this business.",
            done: teamChecked,
            action: { label: "Invite people", href: "/dashboard/business/team" },
          },
          {
            title: "Verify your business",
            description: "Upload your registration documents for review.",
            done: org.verification_status === "verified",
            action: { label: "Start verification", href: "/dashboard/business/verification" },
          },
          {
            title: "Create your first payment link",
            description: "Share it, or print a QR code for each branch.",
            done: hasLink,
            action: { label: "Create link", href: "/dashboard/business/payment-links" },
          },
        ]}
      />
      <PaymentKpis organizationId={org.id} />
    </div>
  );
}
