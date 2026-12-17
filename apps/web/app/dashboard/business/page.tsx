import { Button, Callout, Card, CardBody, CardHeader, PageHeader, StatRow } from "@kivanta/ui";
import { ShieldCheck } from "lucide-react";
import { redirect } from "next/navigation";

import { TimeSeriesChart } from "@/components/charts/time-series-chart";
import { VerificationBadge } from "@/features/organizations/status";
import { getActiveMembership, getSession } from "@/lib/api/server";

export default async function BusinessOverview() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "business");
  if (!membership) redirect("/onboarding");
  const org = membership.organization;

  return (
    <>
      <PageHeader
        title="Collections"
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
        <Callout
          icon={<ShieldCheck />}
          title="Verification required before accepting payments"
          className="mb-6"
        >
          Your business is{" "}
          {org.verification_status === "pending" ? "awaiting review" : "not yet verified"}. Document
          submission opens before payments launch; every submission is reviewed by the Kivanta team.
        </Callout>
      ) : null}
      <StatRow
        items={[
          { label: "Collected today", value: null, unavailableReason: "Payments are not live yet" },
          { label: "Success rate", value: null, unavailableReason: "Payments are not live yet" },
          {
            label: "Awaiting approval",
            value: null,
            unavailableReason: "Payments are not live yet",
          },
        ]}
      />
      <Card className="mt-6">
        <CardHeader title="Payments received" description="Daily totals of successful payments." />
        <CardBody>
          <TimeSeriesChart
            data={[]}
            emptyTitle="No payments yet"
            emptyDescription="Payments appear here once mobile money collections launch and your business is verified."
          />
        </CardBody>
      </Card>
    </>
  );
}
