import {
  type AuditLogEntry,
  type Member,
  type MembershipSummary,
  unwrap,
} from "@kivanta/api-client";
import {
  Badge,
  Card,
  CardBody,
  CardHeader,
  EmptyState,
  PageHeader,
  TBody,
  TD,
  TH,
  THead,
  TR,
  Table,
  TestDataLabel,
} from "@kivanta/ui";
import { ScrollText } from "lucide-react";

import { VerificationBadge } from "@/features/organizations/status";
import { serverApi } from "@/lib/api/server";
import { formatDate, formatDateTime, roleLabel } from "@/lib/format";
import { countries } from "@/lib/countries";

const profileLabels: Record<string, string> = {
  use_case: "Use case",
  registration_type: "Registration type",
  category: "Category",
  business_email: "Business email",
  business_phone: "Business phone",
  address: "Address",
  representative_name: "Authorized representative",
};

export async function OrganizationSettings({
  membership,
  title,
}: {
  membership: MembershipSummary;
  title: string;
}) {
  const org = membership.organization;
  const density = org.kind === "business" ? "comfortable" : "compact";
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
        label={org.kind === "developer" ? <TestDataLabel /> : undefined}
        description="Organization details are read-only for now. Editing comes next."
      />
      <div className="grid gap-6">
        <Card>
          <CardHeader
            title="Profile"
            actions={<VerificationBadge status={org.verification_status} />}
          />
          <CardBody>
            <dl className="grid gap-x-8 gap-y-4 sm:grid-cols-2 lg:grid-cols-3">
              <Detail label="Name" value={org.name} />
              <Detail label="Type" value={org.kind === "business" ? "Business" : "Developer"} />
              <Detail
                label="Country"
                value={countries.find((c) => c.code === org.country_code)?.name ?? org.country_code}
              />
              <Detail label="Your role" value={roleLabel(membership.role)} />
              <Detail label="Created" value={formatDate(org.created_at)} />
              <Detail
                label="Organization ID"
                value={<code className="font-mono text-code">{org.id}</code>}
              />
              {profile.map(([k, v]) => (
                <Detail key={k} label={profileLabels[k] ?? k} value={String(v)} />
              ))}
            </dl>
          </CardBody>
        </Card>
        {members ? <MembersTable members={members} density={density} /> : null}
        {audit ? <AuditTable entries={audit} density={density} /> : null}
      </div>
    </>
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

export function MembersTable({
  members,
  density = "compact",
}: {
  members: Member[];
  density?: "compact" | "comfortable";
}) {
  return (
    <Card>
      <CardHeader title="Members" description="Inviting members is not available yet." />
      <Table density={density}>
        <THead>
          <tr>
            <TH>Name</TH>
            <TH>Email</TH>
            <TH>Role</TH>
            <TH>Status</TH>
            <TH>Joined</TH>
          </tr>
        </THead>
        <TBody>
          {members.map((m) => (
            <TR key={m.user_id}>
              <TD className="font-medium">{m.full_name}</TD>
              <TD className="text-muted-foreground">{m.email}</TD>
              <TD>{roleLabel(m.role)}</TD>
              <TD>
                <Badge>{m.status}</Badge>
              </TD>
              <TD className="text-muted-foreground">{formatDate(m.joined_at)}</TD>
            </TR>
          ))}
        </TBody>
      </Table>
    </Card>
  );
}

function AuditTable({
  entries,
  density,
}: {
  entries: AuditLogEntry[];
  density: "compact" | "comfortable";
}) {
  return (
    <Card>
      <CardHeader
        title="Audit log"
        description="Security-relevant actions in this organization (most recent 100)."
      />
      {entries.length === 0 ? (
        <EmptyState icon={<ScrollText />} title="No audit entries yet" />
      ) : (
        <Table density={density}>
          <THead>
            <tr>
              <TH>Time</TH>
              <TH>Action</TH>
              <TH>Actor</TH>
              <TH>Target</TH>
            </tr>
          </THead>
          <TBody>
            {entries.map((e) => (
              <TR key={e.id}>
                <TD className="whitespace-nowrap text-muted-foreground">
                  {formatDateTime(e.occurred_at)}
                </TD>
                <TD>
                  <code className="font-mono text-code">{e.action}</code>
                </TD>
                <TD className="text-muted-foreground">{e.actor_type}</TD>
                <TD className="text-muted-foreground">{e.target_type ?? "—"}</TD>
              </TR>
            ))}
          </TBody>
        </Table>
      )}
    </Card>
  );
}
