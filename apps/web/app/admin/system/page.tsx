import { Card, CardBody, CardHeader, PageHeader, StatRow } from "@kivanta/ui";

import { adminOutboxStats } from "@/features/organizations/admin-data";

export default async function AdminSystemPage() {
  const outbox = await adminOutboxStats();
  return (
    <>
      <PageHeader
        title="System"
        description="Background processing health. Configuration management will follow."
      />
      <StatRow
        items={[
          { label: "Outbox pending", value: outbox.pending },
          { label: "Processing", value: outbox.processing },
          { label: "Completed", value: outbox.completed },
          { label: "Dead (needs attention)", value: outbox.dead },
        ]}
      />
      <Card className="mt-6">
        <CardHeader title="How background processing works" />
        <CardBody className="text-ui text-muted-foreground">
          The API writes events to the outbox in the same transaction as each change. The worker
          claims them with row locks, retries failures with exponential backoff and marks events
          dead after repeated failure. Dead events indicate a handler or provider problem and should
          be investigated.
        </CardBody>
      </Card>
    </>
  );
}
