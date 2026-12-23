"use client";

import { type VerificationQueueItem, unwrap } from "@kivanta/api-client";
import { useQuery } from "@tanstack/react-query";
import type { ColumnDef } from "@tanstack/react-table";
import { ShieldCheck } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { useState } from "react";

import { DataTable } from "@/components/kivanta/data-table";
import { Alert, AlertDescription } from "@/components/ui/alert";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useWorkColumn } from "@/features/admin/casework";
import { browserApi } from "@/lib/api/browser";
import { formatRelativeDay } from "@/lib/format";

type Filter = "waiting" | "approved" | "rejected";

export const reviewHref = (id: string) => `/admin/verification/${id}` as Route;

export const queueColumns = (filter: Filter): ColumnDef<VerificationQueueItem, unknown>[] => [
  {
    accessorKey: "organization_name",
    header: "Organisation",
    cell: ({ row }) => (
      <Link
        href={reviewHref(row.original.id)}
        className="font-medium hover:text-primary hover:underline"
      >
        {row.original.organization_name}
      </Link>
    ),
  },
  {
    id: "type",
    accessorFn: (r) => (r.organization_kind === "business" ? "Business" : "Developer"),
    header: "Type",
  },
  {
    id: "documents",
    accessorFn: (r) => r.documents_uploaded,
    header: "Documents",
    cell: ({ row }) => (
      <span className="amount">
        {row.original.documents_uploaded} of {row.original.documents_required}
      </span>
    ),
  },
  {
    id: "when",
    accessorFn: (r) => (filter === "waiting" ? r.submitted_at : r.reviewed_at) ?? "",
    header: filter === "waiting" ? "Submitted" : "Decided",
    meta: { numeric: true },
    cell: ({ row }) => (
      <span className="text-muted-foreground">
        {formatRelativeDay(
          filter === "waiting" ? row.original.submitted_at : row.original.reviewed_at,
        )}
      </span>
    ),
  },
];

const verificationId = (v: VerificationQueueItem) => v.id;
const verificationTitle = (v: VerificationQueueItem) => `Verification of ${v.organization_name}`;

export function ReviewQueue() {
  const [filter, setFilter] = useState<Filter>("waiting");
  const work = useWorkColumn<VerificationQueueItem>({
    target: "verification",
    idOf: verificationId,
    titleOf: verificationTitle,
  });
  // Assignees matter while a submission waits; decided ones keep their notes on their page.
  const columns =
    filter === "waiting" ? [...queueColumns(filter), work.column] : queueColumns(filter);
  const queue = useQuery({
    queryKey: ["admin", "verifications", filter],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/verifications", { params: { query: { status: filter } } }),
      ),
  });
  return (
    <div className="grid gap-4">
      <Tabs value={filter} onValueChange={(v) => setFilter(v as Filter)}>
        <TabsList>
          <TabsTrigger value="waiting">Waiting</TabsTrigger>
          <TabsTrigger value="approved">Approved</TabsTrigger>
          <TabsTrigger value="rejected">Rejected</TabsTrigger>
        </TabsList>
      </Tabs>
      {queue.isPending ? (
        <Skeleton className="h-40" />
      ) : queue.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{queue.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={queue.data}
          filterPlaceholder={queue.data.length > 10 ? "Search organisations" : undefined}
          pageSize={20}
          empty={
            <Empty className="border border-border bg-card">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <ShieldCheck />
                </EmptyMedia>
                <EmptyTitle>
                  {filter === "waiting"
                    ? "Nothing waiting for review"
                    : `No ${filter} verifications yet`}
                </EmptyTitle>
                {filter === "waiting" ? (
                  <EmptyDescription>
                    New submissions appear here as soon as they&apos;re sent.
                  </EmptyDescription>
                ) : null}
              </EmptyHeader>
            </Empty>
          }
        />
      )}
      {work.sheet}
    </div>
  );
}
