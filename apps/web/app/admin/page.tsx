import { Card, CardBody, CardHeader, PageHeader, StatRow } from "@kivanta/ui";

import {
  adminOrganizations,
  adminOutboxStats,
  adminUsers,
} from "@/features/organizations/admin-data";
import { getSession } from "@/lib/api/server";

export default async function AdminOverview() {
  const session = await getSession();
  const can = (p: string) => session?.platform.permissions.includes(p) ?? false;
  const [orgs, users, outbox] = await Promise.all([
    can("platform.organizations.read") ? adminOrganizations() : null,
    can("platform.users.read") ? adminUsers() : null,
    can("platform.system.manage") ? adminOutboxStats() : null,
  ]);
  const capped = (n: number) => (n >= 200 ? "200+" : n);
  return (
    <>
      <PageHeader
        title="Platform overview"
        description="Live figures from the platform database. Payment and provider metrics appear once those systems exist."
      />
      <StatRow
        items={[
          {
            label: "Users",
            value: users ? capped(users.length) : null,
            unavailableReason: "Requires platform.users.read",
          },
          {
            label: "Developer orgs",
            value: orgs
              ? capped(orgs.filter((o) => o.organization.kind === "developer").length)
              : null,
            unavailableReason: "Requires platform.organizations.read",
          },
          {
            label: "Business orgs",
            value: orgs
              ? capped(orgs.filter((o) => o.organization.kind === "business").length)
              : null,
            unavailableReason: "Requires platform.organizations.read",
          },
          { label: "Transactions", value: null, unavailableReason: "Payments are not live yet" },
        ]}
      />
      <Card className="mt-6">
        <CardHeader
          title="Background processing"
          description="Transactional outbox, processed by the worker."
        />
        <CardBody>
          {outbox ? (
            <dl className="grid gap-4 sm:grid-cols-4">
              {(["pending", "processing", "completed", "dead"] as const).map((k) => (
                <div key={k}>
                  <dt className="text-caption text-muted-foreground capitalize">{k}</dt>
                  <dd
                    className={`amount mt-1 text-heading ${k === "dead" && outbox[k] > 0 ? "text-destructive" : ""}`}
                  >
                    {outbox[k]}
                  </dd>
                </div>
              ))}
            </dl>
          ) : (
            <p className="text-ui text-muted-foreground">Requires platform.system.manage.</p>
          )}
        </CardBody>
      </Card>
    </>
  );
}
