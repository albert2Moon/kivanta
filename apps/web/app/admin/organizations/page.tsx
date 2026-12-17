import { Badge, Card, EmptyState, PageHeader, TBody, TD, TH, THead, TR, Table } from "@kivanta/ui";
import { Building2 } from "lucide-react";

import { VerificationBadge } from "@/features/organizations/status";
import { adminOrganizations } from "@/features/organizations/admin-data";
import { formatDate } from "@/lib/format";

export default async function AdminOrganizationsPage() {
  const orgs = await adminOrganizations();
  return (
    <>
      <PageHeader
        title="Organizations"
        description="Most recent 200 organizations. Verification review and suspension tools will follow."
      />
      <Card>
        {orgs.length === 0 ? (
          <EmptyState icon={<Building2 />} title="No organizations" />
        ) : (
          <Table>
            <THead>
              <tr>
                <TH>Name</TH>
                <TH>Type</TH>
                <TH>Country</TH>
                <TH>Verification</TH>
                <TH>Members</TH>
                <TH>Projects</TH>
                <TH>Created</TH>
              </tr>
            </THead>
            <TBody>
              {orgs.map(({ organization: o, member_count, project_count }) => (
                <TR key={o.id}>
                  <TD className="font-medium">
                    {o.name}
                    {o.status !== "active" ? (
                      <Badge tone="destructive" className="ml-2">
                        {o.status}
                      </Badge>
                    ) : null}
                  </TD>
                  <TD className="capitalize">{o.kind}</TD>
                  <TD>{o.country_code}</TD>
                  <TD>
                    <VerificationBadge status={o.verification_status} />
                  </TD>
                  <TD className="tabular-nums">{member_count}</TD>
                  <TD className="tabular-nums">{project_count}</TD>
                  <TD className="text-muted-foreground">{formatDate(o.created_at)}</TD>
                </TR>
              ))}
            </TBody>
          </Table>
        )}
      </Card>
    </>
  );
}
