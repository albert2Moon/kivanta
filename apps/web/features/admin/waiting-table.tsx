"use client";

import type { VerificationQueueItem } from "@kivanta/api-client";

import { DataTable } from "@/components/kivanta/data-table";
import { queueColumns } from "@/features/verification/review-queue";

export function WaitingVerificationsTable({ items }: { items: VerificationQueueItem[] }) {
  return <DataTable columns={queueColumns("waiting")} data={items} pageSize={5} />;
}
