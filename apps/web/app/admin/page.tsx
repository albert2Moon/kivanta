import { KpiRow } from "@/components/kivanta/kpi-row";
import { PageHeader } from "@/components/kivanta/page-header";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { adminOrganizations, adminOutboxStats, adminUsers } from "@/features/admin/data";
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
  const kpis = [
    users ? { label: "Users", value: capped(users.length) } : null,
    orgs
      ? {
          label: "Developer organisations",
          value: capped(orgs.filter((o) => o.organization.kind === "developer").length),
        }
      : null,
    orgs
      ? {
          label: "Businesses",
          value: capped(orgs.filter((o) => o.organization.kind === "business").length),
        }
      : null,
  ].filter((k) => k !== null);
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Platform overview"
        description="Live figures from the platform database. Payment and provider figures appear once those systems exist."
      />
      {kpis.length > 0 ? <KpiRow items={kpis} /> : null}
      {outbox ? (
        <Card>
          <CardHeader>
            <CardTitle>Background processing</CardTitle>
            <CardDescription>Events queued by the API and processed by the worker.</CardDescription>
          </CardHeader>
          <CardContent>
            <dl className="grid gap-4 sm:grid-cols-4">
              {(["pending", "processing", "completed", "dead"] as const).map((k) => (
                <div key={k}>
                  <dt className="text-caption text-muted-foreground">
                    {k.charAt(0).toUpperCase() + k.slice(1)}
                  </dt>
                  <dd
                    className={`amount mt-1 text-heading ${k === "dead" && outbox[k] > 0 ? "text-destructive" : ""}`}
                  >
                    {outbox[k]}
                  </dd>
                </div>
              ))}
            </dl>
          </CardContent>
        </Card>
      ) : null}
    </div>
  );
}
