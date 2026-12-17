import { type MembershipSummary, unwrap } from "@kivanta/api-client";

import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { VerificationBadge } from "@/features/organizations/status";
import { AuditTable, MembersTable } from "@/features/organizations/tables";
import { serverApi } from "@/lib/api/server";
import { countries } from "@/lib/countries";
import { formatDate, roleLabel } from "@/lib/format";

const profileLabels: Record<string, string> = {
  use_case: "Use case",
  registration_type: "Registration type",
  category: "Category",
  business_email: "Business email",
  business_phone: "Business phone",
  address: "Address",
  representative_name: "Authorised representative",
};

export async function OrganizationSettings({
  membership,
  title,
}: {
  membership: MembershipSummary;
  title: string;
}) {
  const org = membership.organization;
  const isBusiness = org.kind === "business";
  const noun = isBusiness ? "Business" : "Organisation";
  const density = isBusiness ? "comfortable" : "compact";
  const can = (p: string) => membership.permissions.includes(p);
  const api = await serverApi();
  const [members, audit] = await Promise.all([
    can("members.read")
      ? api
          .GET("/v1/organizations/{organization_id}/members", {
            params: { path: { organization_id: org.id } },
          })
          .then(unwrap)
      : null,
    can("audit.read")
      ? api
          .GET("/v1/organizations/{organization_id}/audit-logs", {
            params: { path: { organization_id: org.id } },
          })
          .then(unwrap)
      : null,
  ]);
  const profile = Object.entries((org.profile ?? {}) as Record<string, unknown>).filter(
    ([, v]) => typeof v === "string" && v,
  );

  return (
    <>
      <PageHeader
        title={title}
        label={isBusiness ? undefined : <TestDataLabel />}
        description={`${noun} details are read-only for now. Editing comes next.`}
      />
      <div className="grid gap-8">
        <Card>
          <CardHeader>
            <CardTitle>Profile</CardTitle>
            <CardAction>
              <VerificationBadge status={org.verification_status} />
            </CardAction>
          </CardHeader>
          <CardContent>
            <dl className="grid gap-x-8 gap-y-4 sm:grid-cols-2 lg:grid-cols-3">
              <Detail label="Name" value={org.name} />
              <Detail label="Type" value={isBusiness ? "Business" : "Developer"} />
              <Detail
                label="Country"
                value={countries.find((c) => c.code === org.country_code)?.name ?? org.country_code}
              />
              <Detail label="Your role" value={roleLabel(membership.role)} />
              <Detail label="Created" value={formatDate(org.created_at)} />
              <Detail
                label={`${noun} ID`}
                value={<code className="font-mono text-code">{org.id}</code>}
              />
              {profile.map(([k, v]) => (
                <Detail key={k} label={profileLabels[k] ?? k} value={String(v)} />
              ))}
            </dl>
          </CardContent>
        </Card>
        {members ? (
          <section className="grid gap-3">
            <SectionTitle title="Members" description="Inviting members is not available yet." />
            <MembersTable members={members} density={density} />
          </section>
        ) : null}
        {audit ? (
          <section className="grid gap-3">
            <SectionTitle
              title="Audit log"
              description={`Security-relevant actions in this ${noun.toLowerCase()} (most recent 100).`}
            />
            <AuditTable entries={audit} density={density} />
          </section>
        ) : null}
      </div>
    </>
  );
}

function SectionTitle({ title, description }: { title: string; description: string }) {
  return (
    <div>
      <h2 className="text-heading">{title}</h2>
      <CardDescription>{description}</CardDescription>
    </div>
  );
}

function Detail({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="text-caption text-muted-foreground">{label}</dt>
      <dd className="mt-0.5 text-ui break-words">{value}</dd>
    </div>
  );
}
