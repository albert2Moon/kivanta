import type { Route } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { StateLabel, sentenceCase } from "@/components/kivanta/status-text";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { AuditLogView, ProjectsControl } from "@/features/admin/control-views";
import { CasesControl } from "@/features/admin/casework";
import { OrganizationPayoutsPause } from "@/features/admin/payouts-control";
import { OrganizationPlanControl } from "@/features/admin/plan-control";
import { SuspensionControl } from "@/features/admin/suspension-control";
import { VerificationBadge } from "@/features/organizations/status";
import { MembersTable } from "@/features/organizations/tables";
import { getSession, serverApi } from "@/lib/api/server";
import { countries } from "@/lib/countries";
import { displayEmail, formatDate, formatDateTimeEat } from "@/lib/format";

const profileLabels: Record<string, string> = {
  use_case: "Use case",
  registration_type: "Registration type",
  category: "Category",
  business_email: "Business email",
  business_phone: "Business phone",
  address: "Address",
  representative_name: "Authorised representative",
};

export default async function AdminOrganizationPage({
  params,
}: {
  params: Promise<{ organizationId: string }>;
}) {
  const { organizationId } = await params;
  const session = await getSession();
  const can = (p: string) => session?.platform.permissions.includes(p) ?? false;
  const api = await serverApi();
  const { data, response } = await api.GET("/v1/admin/organizations/{organization_id}", {
    params: { path: { organization_id: organizationId } },
  });
  if (response.status === 404 || !data) notFound();
  const d = data.data;
  const org = d.organization;
  const suspended = org.status === "suspended";
  // Closed by an owner: records stay readable here, but nothing can be changed.
  const closed = Boolean(d.closed_at);
  const manage = can("platform.organizations.manage") && !closed;
  const profile = Object.entries(org.profile ?? {}).filter(([, v]) => v);

  return (
    <div className="grid gap-6">
      <Link
        href={"/admin/organizations" as Route}
        className="text-ui text-muted-foreground hover:text-foreground"
      >
        ← Organisations
      </Link>
      <PageHeader
        title={org.name}
        label={<StateLabel state={closed ? "closed" : org.status} />}
        description={`${org.kind === "business" ? "Business" : "Developer"} organisation, created ${formatDate(org.created_at)} by ${d.created_by_name}`}
        actions={
          manage ? (
            <SuspensionControl
              endpoint={`/v1/admin/organizations/${org.id}/suspension`}
              suspended={suspended}
              name={org.name}
              consequence="Its members lose access straight away and its API keys stop working. You can restore it later."
            />
          ) : null
        }
      />
      {closed ? (
        <Alert>
          <AlertTitle>
            Closed {formatDateTimeEat(d.closed_at)}
            {d.closed_by_name ? ` by ${d.closed_by_name}` : ""}
          </AlertTitle>
          <AlertDescription>
            Its dashboard, payment links and API keys no longer work. Payments, payouts, invoices
            and the audit log are kept, so this page is read-only.
          </AlertDescription>
        </Alert>
      ) : null}
      {suspended ? (
        <Alert variant="destructive">
          <AlertTitle>Suspended {formatDateTimeEat(d.suspended_at)}</AlertTitle>
          <AlertDescription>{d.suspension_reason}</AlertDescription>
        </Alert>
      ) : null}
      <div className="grid items-start gap-6 lg:grid-cols-[1.4fr_1fr]">
        <Card>
          <CardHeader>
            <CardTitle>Profile</CardTitle>
          </CardHeader>
          <CardContent>
            <dl className="grid gap-x-8 gap-y-4 sm:grid-cols-2">
              <Detail
                label="Owner"
                value={
                  displayEmail(d.created_by_email) === "—"
                    ? d.created_by_name
                    : `${d.created_by_name} (${d.created_by_email})`
                }
              />
              <Detail
                label="Country"
                value={countries.find((c) => c.code === org.country_code)?.name ?? org.country_code}
              />
              <Detail label="Slug" value={org.slug} />
              <Detail label="Organisation ID" value={org.id} mono />
              {profile.map(([k, v]) => (
                <Detail
                  key={k}
                  label={profileLabels[k] ?? k}
                  value={k === "registration_type" ? sentenceCase(String(v)) : String(v)}
                />
              ))}
            </dl>
          </CardContent>
        </Card>
        <div className="grid gap-6">
          <Card>
            <CardHeader>
              <CardTitle>Verification</CardTitle>
              <CardAction>
                <VerificationBadge status={org.verification_status} />
              </CardAction>
            </CardHeader>
            <CardContent className="text-ui">
              {d.verification_id ? (
                <Link
                  href={`/admin/verification/${d.verification_id}` as Route}
                  className="font-medium text-primary underline-offset-4 hover:underline"
                >
                  Open the review ({sentenceCase(d.verification_review_status ?? "not_started")})
                </Link>
              ) : (
                <span className="text-muted-foreground">Nothing submitted yet.</span>
              )}
            </CardContent>
          </Card>
          {can("platform.organizations.read") && !closed ? (
            <OrganizationPlanControl
              organizationId={org.id}
              canManage={can("platform.organizations.manage")}
            />
          ) : null}
          {can("platform.transactions.read") && !closed ? (
            <OrganizationPayoutsPause organizationId={org.id} />
          ) : null}
        </div>
      </div>
      <Section title="Members">
        <MembersTable members={d.members} />
      </Section>
      <Section title="Projects">
        <ProjectsControl organizationId={org.id} canManage={manage} />
      </Section>
      <Section title="Cases">
        <CasesControl organizationId={org.id} />
      </Section>
      {can("platform.audit.read") ? (
        <Section title="Activity">
          <AuditLogView organizationId={org.id} />
        </Section>
      ) : null}
    </div>
  );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="grid gap-3">
      <h2 className="text-heading">{title}</h2>
      {children}
    </section>
  );
}

function Detail({ label, value, mono }: { label: string; value: string; mono?: boolean }) {
  return (
    <div className="min-w-0">
      <dt className="text-caption text-muted-foreground">{label}</dt>
      <dd className={mono ? "mt-0.5 font-mono text-code break-all" : "mt-0.5 text-ui break-words"}>
        {value}
      </dd>
    </div>
  );
}
