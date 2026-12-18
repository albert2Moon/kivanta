"use client";

import { type Schemas, unwrap } from "@kivanta/api-client";
import { useQuery } from "@tanstack/react-query";
import type { ColumnDef } from "@tanstack/react-table";
import { useMemo, useState } from "react";

import { DataTable } from "@/components/kivanta/data-table";
import { KpiRow } from "@/components/kivanta/kpi-row";
import { OptionSelect } from "@/components/kivanta/option-select";
import { PageHeader } from "@/components/kivanta/page-header";
import { StatusText } from "@/components/kivanta/status-text";
import { Amount } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { EnvironmentBadge } from "@/features/organizations/status";
import { useActiveMembership } from "@/features/organizations/org-context";
import { ProjectPicker } from "@/features/payments/project-picker";
import { useProjects } from "@/features/projects/queries";
import { browserApi } from "@/lib/api/browser";
import { useCursorPages } from "@/lib/use-cursor-pages";
import { formatDate, formatDateTime } from "@/lib/format";

type Log = Schemas["RequestLog"];
type Day = Schemas["UsageDay"];

const environmentOptions = [
  { value: "all", label: "All environments" },
  { value: "sandbox", label: "Test" },
  { value: "live", label: "Live" },
];
const plural = (n: number, word: string) =>
  `${n.toLocaleString("en-UG")} ${word}${n === 1 ? "" : "s"}`;
const env = (v: string) => (v === "all" ? undefined : (v as "sandbox" | "live"));

function Nothing({ title, description }: { title: string; description: string }) {
  return (
    <Empty className="border border-border">
      <EmptyHeader>
        <EmptyTitle>{title}</EmptyTitle>
        <EmptyDescription>{description}</EmptyDescription>
      </EmptyHeader>
    </Empty>
  );
}

/* ------------------------------------------------------------- Request logs */

export function RequestLogsView() {
  const { organization } = useActiveMembership();
  const projects = useProjects(organization.id);
  const [projectId, setProjectId] = useState("");
  const [environment, setEnvironment] = useState("all");
  const [outcome, setOutcome] = useState("all");
  const [requestId, setRequestId] = useState("");
  const activeProject = projectId || projects.data?.[0]?.id;
  const logs = useCursorPages({
    queryKey: ["projects", activeProject, "request-logs"],
    filters: [environment, outcome, requestId],
    enabled: Boolean(activeProject),
    refetchInterval: 10_000,
    fetchPage: async ({ before, limit }) =>
      unwrap(
        await browserApi.GET("/v1/projects/{project_id}/request-logs", {
          params: {
            path: { project_id: activeProject! },
            query: {
              environment: env(environment),
              outcome: outcome === "all" ? undefined : outcome,
              request_id: requestId.trim() || undefined,
              limit,
              before,
            },
          },
        }),
      ),
  });
  const columns = useMemo<ColumnDef<Log, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Time",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTime(row.original.created_at)}
          </span>
        ),
      },
      {
        id: "request",
        header: "Request",
        cell: ({ row }) => (
          <code className="font-mono text-code">
            {row.original.method} {row.original.route}
          </code>
        ),
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => (
          <StatusText
            tone={
              row.original.status >= 500 ? "blocked" : row.original.status >= 400 ? "off" : "on"
            }
          >
            {row.original.status}
          </StatusText>
        ),
      },
      {
        accessorKey: "duration_ms",
        header: "Duration",
        meta: { numeric: true },
        cell: ({ row }) => `${row.original.duration_ms} ms`,
      },
      {
        id: "key",
        header: "Key",
        cell: ({ row }) => (
          <span className="font-mono text-code text-muted-foreground">
            {row.original.key_prefix ? `${row.original.key_prefix}…` : "deleted key"}
          </span>
        ),
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        accessorKey: "request_id",
        header: "Request id",
        cell: ({ row }) => (
          <span
            className="font-mono text-code text-muted-foreground"
            title={row.original.request_id ?? undefined}
          >
            {row.original.request_id ? `${row.original.request_id.slice(0, 8)}…` : "—"}
          </span>
        ),
      },
    ],
    [],
  );
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Request logs"
        description="Requests made with your API keys over the last 30 days. Only metadata is kept: no headers or bodies, so no secrets."
      />
      {projects.data && projects.data.length > 0 ? (
        <div className="flex flex-wrap gap-3">
          <div className="w-64">
            <ProjectPicker
              projects={projects.data}
              value={activeProject ?? ""}
              onValueChange={setProjectId}
            />
          </div>
          <div className="w-44">
            <OptionSelect
              value={environment}
              onValueChange={setEnvironment}
              options={environmentOptions}
            />
          </div>
          <div className="w-44">
            <OptionSelect
              value={outcome}
              onValueChange={setOutcome}
              options={[
                { value: "all", label: "All outcomes" },
                { value: "success", label: "Successful (2xx)" },
                { value: "client_error", label: "Client errors (4xx)" },
                { value: "server_error", label: "Server errors (5xx)" },
              ]}
            />
          </div>
          <Input
            className="w-72"
            placeholder="Request id (x-request-id)"
            value={requestId}
            onChange={(e) => setRequestId(e.target.value)}
          />
        </div>
      ) : null}
      {projects.isPending ? (
        <Skeleton className="h-40" />
      ) : !activeProject ? (
        <Nothing
          title="No projects yet"
          description="Create a project and an API key to start making requests."
        />
      ) : logs.isPending ? (
        <Skeleton className="h-40" />
      ) : logs.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{logs.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={logs.rows}
          server={logs.paging}
          empty={
            <Nothing
              title="No requests"
              description="Requests made with this project's keys appear here within seconds."
            />
          }
        />
      )}
    </div>
  );
}

/* -------------------------------------------------------------------- Usage */

export function UsageView() {
  const { organization } = useActiveMembership();
  const [days, setDays] = useState("30");
  const [environment, setEnvironment] = useState("all");
  const usage = useQuery({
    queryKey: ["organizations", organization.id, "usage", days, environment],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/usage", {
          params: {
            path: { organization_id: organization.id },
            query: { days: Number(days), environment: env(environment) },
          },
        }),
      ),
  });
  const columns = useMemo<ColumnDef<Day, unknown>[]>(
    () => [
      { accessorKey: "day", header: "Day", cell: ({ row }) => formatDate(row.original.day) },
      { accessorKey: "project_name", header: "Project" },
      { accessorKey: "requests", header: "Requests", meta: { numeric: true } },
      { accessorKey: "failed_requests", header: "Errors", meta: { numeric: true } },
      { accessorKey: "payments", header: "Payments", meta: { numeric: true } },
      { accessorKey: "succeeded_payments", header: "Successful", meta: { numeric: true } },
      {
        accessorKey: "collected_minor",
        header: "Collected",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.collected_minor} />,
      },
      { accessorKey: "messages", header: "Messages", meta: { numeric: true } },
      { accessorKey: "credits_used", header: "Credits used", meta: { numeric: true } },
    ],
    [],
  );
  const sum = (k: keyof Day) =>
    (usage.data ?? []).reduce((n, d) => n + (typeof d[k] === "number" ? (d[k] as number) : 0), 0);
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Usage"
        description="API requests, payments and messages per project and day (Kampala time), counted from your records."
      />
      <div className="flex flex-wrap gap-3">
        <div className="w-40">
          <OptionSelect
            value={days}
            onValueChange={setDays}
            options={[
              { value: "7", label: "Last 7 days" },
              { value: "30", label: "Last 30 days" },
            ]}
          />
        </div>
        <div className="w-44">
          <OptionSelect
            value={environment}
            onValueChange={setEnvironment}
            options={environmentOptions}
          />
        </div>
      </div>
      {usage.isPending ? (
        <Skeleton className="h-40" />
      ) : usage.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{usage.error.message}</AlertDescription>
        </Alert>
      ) : usage.data.length === 0 ? (
        <Nothing
          title="No usage yet"
          description="Usage appears once your keys make requests, payments or messages."
        />
      ) : (
        <>
          <KpiRow
            items={[
              {
                label: "Requests",
                value: sum("requests").toLocaleString("en-UG"),
                footnote: plural(sum("failed_requests"), "error"),
              },
              {
                label: "Payments",
                value: sum("payments").toLocaleString("en-UG"),
                footnote: `${sum("succeeded_payments").toLocaleString("en-UG")} successful`,
              },
              {
                label: "Collected",
                value: <Amount value={sum("collected_minor")} size="display" />,
              },
              {
                label: "Messages",
                value: sum("messages").toLocaleString("en-UG"),
                footnote: plural(sum("credits_used"), "credit"),
              },
            ]}
          />
          <DataTable columns={columns} data={usage.data} />
        </>
      )}
    </div>
  );
}
