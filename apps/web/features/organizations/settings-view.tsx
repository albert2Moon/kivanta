import { type MembershipSummary, unwrap } from "@kivanta/api-client";

import { PageHeader } from "@/components/kivanta/page-header";
import { sentenceCase } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { ProfileForm } from "@/features/organizations/profile-form";
import { CloseOrganizationCard, ExportsCard } from "@/features/data/data-cards";
import { SecurityCard } from "@/features/organizations/security-card";
import { VerificationBadge } from "@/features/organizations/status";
import { AuditTable } from "@/features/organizations/tables";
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
  ownMfaEnabled,
}: {
  membership: MembershipSummary;
  title: string;
  ownMfaEnabled: boolean;
}) {
  const org = membership.organization;
  const isBusiness = org.kind === "business";
  const noun = isBusiness ? "Business" : "Organisation";
  const density = isBusiness ? "comfortable" : "compact";
  const can = (p: string) => membership.permissions.includes(p);
  const api = await serverApi();
  const [audit] = await Promise.all([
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
        description={
          can("organization.update")
            ? `Your ${noun.toLowerCase()} profile and the audit log.`
            : `Your role can view these details but not change them.`
        }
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
            {can("organization.update") ? (
              <ProfileForm organization={org} />
            ) : (
              <dl className="grid gap-x-8 gap-y-4 sm:grid-cols-2 lg:grid-cols-3">
                <Detail label="Name" value={org.name} />
                <Detail
                  label="Country"
                  value={
                    countries.find((c) => c.code === org.country_code)?.name ?? org.country_code
                  }
                />
                {profile.map(([k, v]) => (
                  <Detail
                    key={k}
                    label={profileLabels[k] ?? k}
                    value={k === "registration_type" ? sentenceCase(String(v)) : String(v)}
                  />
                ))}
              </dl>
            )}
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>Account</CardTitle>
          </CardHeader>
          <CardContent>
            <dl className="grid gap-x-8 gap-y-4 sm:grid-cols-2 lg:grid-cols-4">
              <Detail label="Type" value={isBusiness ? "Business" : "Developer"} />
              <Detail label="Your role" value={roleLabel(membership.role)} />
              <Detail label="Created" value={formatDate(org.created_at)} />
              <Detail
                label={`${noun} ID`}
                value={<code className="font-mono text-code">{org.id}</code>}
              />
            </dl>
          </CardContent>
        </Card>
        {can("members.read") ? (
          <SecurityCard
            organizationId={org.id}
            isOwner={membership.role === "org_owner"}
            ownMfaEnabled={ownMfaEnabled}
            accountHref={`/dashboard/${org.kind}/account`}
            teamHref={`/dashboard/${org.kind}/team`}
          />
        ) : null}
        {membership.role === "org_owner" ? (
          <section id="data" className="grid scroll-mt-20 gap-6">
            <ExportsCard organizationId={org.id} />
            <CloseOrganizationCard organizationId={org.id} name={org.name} />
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
