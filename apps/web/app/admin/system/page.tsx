import { KpiRow } from "@/components/kivanta/kpi-row";
import { PageHeader } from "@/components/kivanta/page-header";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { FailedJobs } from "@/features/admin/control-views";
import { adminOutboxStats } from "@/features/admin/data";

export default async function AdminSystemPage() {
  const outbox = await adminOutboxStats();
  return (
    <div className="grid gap-6">
      <PageHeader
        title="System"
        description="Background processing health. Configuration management comes next."
      />
      <KpiRow
        items={[
          { label: "Pending", value: outbox.pending },
          { label: "Processing", value: outbox.processing },
          { label: "Completed", value: outbox.completed },
          { label: "Dead (needs attention)", value: outbox.dead },
        ]}
      />
      <section className="grid gap-3">
        <div>
          <h2 className="text-heading">Failed jobs</h2>
          <p className="text-ui text-muted-foreground">
            Jobs that exhausted their retries. Fix the cause first, then retry.
          </p>
        </div>
        <FailedJobs />
      </section>
      <Card>
        <CardHeader>
          <CardTitle>How background processing works</CardTitle>
        </CardHeader>
        <CardContent className="text-ui text-muted-foreground">
          The API writes events in the same transaction as each change. The worker claims them,
          retries failures with increasing delays and marks an event dead after repeated failures.
          Dead events point to a handler or provider problem and need investigating.
        </CardContent>
      </Card>
    </div>
  );
}
