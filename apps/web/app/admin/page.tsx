import type { Route } from "next";
import Link from "next/link";

import { KpiRow } from "@/components/kivanta/kpi-row";
import { PageHeader } from "@/components/kivanta/page-header";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import {
  adminOrganizations,
  adminOutboxStats,
  adminUsers,
  adminVerificationQueue,
} from "@/features/admin/data";
import { MyWork } from "@/features/admin/casework";
import { WaitingVerificationsTable } from "@/features/admin/waiting-table";
import { getSession } from "@/lib/api/server";
import { cn } from "@/lib/utils";

const TWO_DAYS_MS = 2 * 86_400_000;

/** Verifications waiting longer than two days (evaluated per request). */
function countOverdue(items: { submitted_at?: string | null }[]): number {
  const now = Date.now();
  return items.filter((w) => w.submitted_at && now - Date.parse(w.submitted_at) > TWO_DAYS_MS)
    .length;
}

export default async function AdminOverview() {
  const session = await getSession();
  const can = (p: string) => session?.platform.permissions.includes(p) ?? false;
  const [orgs, users, outbox, waiting] = await Promise.all([
    can("platform.organizations.read") ? adminOrganizations() : null,
    can("platform.users.read") ? adminUsers() : null,
    can("platform.system.manage") ? adminOutboxStats() : null,
    can("platform.organizations.read") ? adminVerificationQueue() : null,
  ]);
  const capped = (n: number) => (n >= 200 ? "200+" : String(n));
  const business = orgs?.filter((o) => o.organization.kind === "business").length ?? 0;
  const developer = orgs ? orgs.length - business : 0;
  const overdue = waiting ? countOverdue(waiting) : 0;

  const kpis = [
    orgs
      ? {
          label: "Active organisations",
          value: capped(orgs.length),
          footnote: `${business} business, ${developer} developer`,
        }
      : null,
    users ? { label: "Users", value: capped(users.length) } : null,
    waiting
      ? {
          label: "Waiting for verification",
          value: String(waiting.length),
          footnote: overdue ? `${overdue} waiting over 2 days` : "None overdue",
        }
      : null,
    outbox
      ? {
          label: "Failed background jobs",
          value: <span className={cn(outbox.dead > 0 && "text-destructive")}>{outbox.dead}</span>,
          footnote:
            outbox.dead > 0 ? "Events that exhausted their retries" : "All events processed",
        }
      : null,
  ].filter((k) => k !== null);

  const attention: { title: string; detail: string; urgent: boolean }[] = [];
  if (outbox && outbox.dead > 0)
    attention.push({
      title: `${outbox.dead} background jobs failed`,
      detail: "They exhausted their retries. See System for details.",
      urgent: true,
    });
  if (overdue > 0)
    attention.push({
      title: `${overdue} verifications waiting over 2 days`,
      detail: "Organisations can't go live until they're reviewed.",
      urgent: false,
    });
  if (outbox && outbox.pending > 100)
    attention.push({
      title: `${outbox.pending} events queued`,
      detail: "The worker may be behind or stopped.",
      urgent: false,
    });

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Platform overview"
        description="Live figures across every organisation. Payment and provider figures appear once collections are live."
      />
      {kpis.length > 0 ? <KpiRow items={kpis} /> : null}
      <div className="grid items-start gap-6 lg:grid-cols-[1.6fr_1fr]">
        {waiting ? (
          <Card>
            <CardHeader>
              <CardTitle>Waiting for verification</CardTitle>
              {waiting.length > 0 ? (
                <CardAction>
                  <Link
                    href={"/admin/verification" as Route}
                    className="text-ui font-medium text-primary underline-offset-4 hover:underline"
                  >
                    Review all {waiting.length}
                  </Link>
                </CardAction>
              ) : null}
            </CardHeader>
            <CardContent>
              {waiting.length > 0 ? (
                <WaitingVerificationsTable items={waiting} />
              ) : (
                <Empty className="py-8">
                  <EmptyHeader>
                    <EmptyTitle>Nothing waiting</EmptyTitle>
                    <EmptyDescription>New submissions appear here.</EmptyDescription>
                  </EmptyHeader>
                </Empty>
              )}
            </CardContent>
          </Card>
        ) : null}
        <div className="grid gap-6">
          {can("platform.organizations.read") ? <MyWork /> : null}
          <Card>
            <CardHeader>
              <CardTitle>Needs attention</CardTitle>
            </CardHeader>
            <CardContent>
              {attention.length === 0 ? (
                <p className="text-ui text-muted-foreground">Nothing needs attention right now.</p>
              ) : (
                <ul className="grid divide-y divide-border">
                  {attention.map((a) => (
                    <li key={a.title} className="flex gap-3 py-3 first:pt-0 last:pb-0">
                      <span
                        aria-hidden
                        className={cn(
                          "mt-1.5 size-[7px] shrink-0 rounded-full",
                          a.urgent ? "bg-destructive" : "border-[1.5px] border-graphite-400",
                        )}
                      />
                      <div>
                        <p className="text-ui font-medium">{a.title}</p>
                        <p className="text-ui text-muted-foreground">{a.detail}</p>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </CardContent>
          </Card>
        </div>
      </div>
    </div>
  );
}
