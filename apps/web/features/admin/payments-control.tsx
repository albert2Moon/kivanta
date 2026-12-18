"use client";

import { ApiRequestError, type Schemas, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { ColumnDef } from "@tanstack/react-table";
import { RefreshCw, RotateCcw } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { KpiRow } from "@/components/kivanta/kpi-row";
import { OptionSelect } from "@/components/kivanta/option-select";
import { StatusText } from "@/components/kivanta/status-text";
import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { EnvironmentBadge } from "@/features/organizations/status";
import { PaymentDetailSheet, badgeStatus } from "@/features/payments/transactions-view";
import { ConnectionActions } from "@/features/admin/provider-credentials";
import { browserApi } from "@/lib/api/browser";
import { useCursorPages } from "@/lib/use-cursor-pages";
import { formatDateTimeEat } from "@/lib/format";

type ControlPayment = Schemas["ControlPayment"];
type Endpoint = Schemas["ControlEndpoint"];
type FailedDelivery = Schemas["FailedDelivery"];
type FailedMessage = Schemas["FailedMessage"];
type Purchase = Schemas["ControlPurchase"];
type Connection = Schemas["ProviderConnection"];
type Health = Schemas["ProviderHealth"];

async function ensureOk(result: { error?: unknown; response: Response }) {
  if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
}

const providerName: Record<string, string> = {
  mtn_momo_ug: "MTN MoMo",
  mtn_momo_disbursement_ug: "MTN MoMo payouts",
  airtel_money_ug: "Airtel Money",
  africastalking: "Africa's Talking",
  email: "Email (SMTP)",
};

const purposeLabel: Record<string, string> = {
  payments: "Payments",
  payouts: "Payouts",
  sms: "SMS",
  email: "Email",
};

const percent = (part: number, whole: number) =>
  whole === 0 ? "—" : `${Math.round((part / whole) * 100)}%`;

function Section({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: React.ReactNode;
}) {
  return (
    <section className="grid gap-3">
      <div>
        <h2 className="text-heading">{title}</h2>
        {description ? <p className="text-ui text-muted-foreground">{description}</p> : null}
      </div>
      {children}
    </section>
  );
}

function Nothing({ title, description }: { title: string; description: string }) {
  return (
    <Empty className="border border-border bg-card">
      <EmptyHeader>
        <EmptyTitle>{title}</EmptyTitle>
        <EmptyDescription>{description}</EmptyDescription>
      </EmptyHeader>
    </Empty>
  );
}

function Failed({ error }: { error: Error }) {
  return (
    <Alert variant="destructive">
      <AlertDescription>{error.message}</AlertDescription>
    </Alert>
  );
}

const orgLink = (id: string, name: string) => (
  <Link href={`/admin/organizations/${id}` as Route} className="hover:text-primary hover:underline">
    {name}
  </Link>
);

/* ---------------------------------------------------------------- Providers */

function ConnectionsTable({ connections }: { connections: Connection[] }) {
  const columns = useMemo<ColumnDef<Connection, unknown>[]>(
    () => [
      {
        accessorKey: "provider",
        header: "Provider",
        cell: ({ row }) => providerName[row.original.provider] ?? row.original.provider,
      },
      {
        accessorKey: "purpose",
        header: "Used for",
        cell: ({ row }) => purposeLabel[row.original.purpose] ?? row.original.purpose,
      },
      {
        accessorKey: "configured",
        header: "Status",
        cell: ({ row }) => (
          <StatusText tone={row.original.configured ? "on" : "off"}>
            {row.original.configured ? "Configured" : "Not configured"}
          </StatusText>
        ),
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) =>
          row.original.environment ? (
            <EnvironmentBadge environment={row.original.environment} />
          ) : (
            <span className="text-muted-foreground">—</span>
          ),
      },
      {
        accessorKey: "detail",
        header: "Details",
        cell: ({ row }) => (
          <div className="grid">
            <span className="text-muted-foreground">{row.original.detail}</span>
            {row.original.source ? (
              <span className="text-ui text-muted-foreground">
                {row.original.source === "control"
                  ? `Set in Control${
                      row.original.updated_at
                        ? ` · ${formatDateTimeEat(row.original.updated_at)}`
                        : ""
                    }${row.original.updated_by ? ` by ${row.original.updated_by}` : ""}`
                  : "From the environment file"}
              </span>
            ) : null}
          </div>
        ),
      },
      {
        id: "actions",
        header: () => <span className="sr-only">Actions</span>,
        enableSorting: false,
        cell: ({ row }) => <ConnectionActions connection={row.original} />,
      },
    ],
    [],
  );
  return <DataTable columns={columns} data={connections} />;
}

export function ProvidersControl() {
  const overview = useQuery({
    queryKey: ["admin", "providers"],
    refetchInterval: 30_000,
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/providers")),
  });
  const columns = useMemo<ColumnDef<Health, unknown>[]>(
    () => [
      {
        accessorKey: "provider",
        header: "Provider",
        cell: ({ row }) => providerName[row.original.provider] ?? row.original.provider,
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      { accessorKey: "total", header: "Payments", meta: { numeric: true } },
      {
        id: "success",
        header: "Succeeded",
        meta: { numeric: true },
        cell: ({ row }) => percent(row.original.succeeded, row.original.total - row.original.open),
      },
      { accessorKey: "failed", header: "Failed", meta: { numeric: true } },
      { accessorKey: "expired", header: "Expired", meta: { numeric: true } },
      { accessorKey: "open", header: "Open", meta: { numeric: true } },
      {
        accessorKey: "last_succeeded_at",
        header: "Last success",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {row.original.last_succeeded_at
              ? formatDateTimeEat(row.original.last_succeeded_at)
              : "—"}
          </span>
        ),
      },
      {
        accessorKey: "last_failure_reason",
        header: "Last failure",
        cell: ({ row }) => (
          <span className="text-muted-foreground">
            {row.original.last_failure_reason?.replace(/_/g, " ") ?? "—"}
          </span>
        ),
      },
    ],
    [],
  );
  if (overview.isPending) return <Skeleton className="h-40" />;
  if (overview.isError) return <Failed error={overview.error} />;
  return (
    <>
      <Section
        title="Connections"
        description="Credentials set up here are stored encrypted and used within seconds, in place of the server's environment file. Secrets are never shown again."
      >
        <ConnectionsTable connections={overview.data.connections} />
      </Section>
      <Section
        title="Last 24 hours"
        description="Counted from real payments. Success rate leaves out payments still open."
      >
        <DataTable
          columns={columns}
          data={overview.data.health}
          empty={
            <Nothing
              title="No payments in the last 24 hours"
              description="Health appears once payments go through a provider."
            />
          }
        />
      </Section>
    </>
  );
}

/* ------------------------------------------------------------- Transactions */

const statusOptions = [
  { value: "all", label: "All statuses" },
  { value: "pending", label: "Pending" },
  { value: "succeeded", label: "Successful" },
  { value: "failed", label: "Failed" },
  { value: "expired", label: "Expired" },
];
const environmentOptions = [
  { value: "all", label: "Both environments" },
  { value: "live", label: "Live" },
  { value: "sandbox", label: "Test" },
];
const sourceOptions = [
  { value: "all", label: "All sources" },
  { value: "api", label: "API" },
  { value: "dashboard", label: "Dashboard" },
  { value: "payment_link", label: "Payment link or QR" },
  { value: "bundle", label: "Credit bundle" },
];
const sourceLabel = Object.fromEntries(sourceOptions.map((o) => [o.value, o.label]));

export function TransactionsControl() {
  const queryClient = useQueryClient();
  const [filter, setFilter] = useState({ status: "all", environment: "all", source: "all" });
  const [reference, setReference] = useState("");
  const [openId, setOpenId] = useState<string | null>(null);
  const all = (v: string) => (v === "all" ? undefined : v);
  const payments = useCursorPages({
    queryKey: ["admin", "payments", "list"],
    filters: [filter, reference],
    refetchInterval: 15_000,
    fetchPage: async ({ before, limit }) =>
      unwrap(
        await browserApi.GET("/v1/admin/payments", {
          params: {
            query: {
              status: all(filter.status) as ControlPayment["status"] | undefined,
              environment: all(filter.environment) as ControlPayment["environment"] | undefined,
              source: all(filter.source) as ControlPayment["source"] | undefined,
              reference: reference.trim() || undefined,
              limit,
              before,
            },
          },
        }),
      ),
  });
  const detail = useQuery({
    queryKey: ["admin", "payments", "detail", openId],
    enabled: Boolean(openId),
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/payments/{payment_id}", {
          params: { path: { payment_id: openId! } },
        }),
      ),
  });
  const recheck = useMutation({
    mutationFn: async (id: string) =>
      ensureOk(
        await browserApi.POST("/v1/admin/payments/{payment_id}/recheck", {
          params: { path: { payment_id: id } },
        }),
      ),
    onSuccess: () => {
      toast.success("The worker will check this payment with the provider now");
      setTimeout(() => queryClient.invalidateQueries({ queryKey: ["admin", "payments"] }), 4000);
    },
    onError: (e) => toast.error(e.message),
  });
  const columns = useMemo<ColumnDef<ControlPayment, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Created",
        cell: ({ row }) => (
          <Button variant="link" className="h-auto p-0" onClick={() => setOpenId(row.original.id)}>
            {formatDateTimeEat(row.original.created_at)}
          </Button>
        ),
      },
      {
        accessorKey: "organization_name",
        header: "Organisation",
        cell: ({ row }) => orgLink(row.original.organization_id, row.original.organization_name),
      },
      {
        accessorKey: "source",
        header: "Source",
        cell: ({ row }) => sourceLabel[row.original.source] ?? row.original.source,
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        id: "amount",
        header: "Amount",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.amount.amount_minor} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <TransactionStatusBadge status={badgeStatus(row.original.status)} />,
      },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) =>
          ["created", "pending", "expired"].includes(row.original.status) ? (
            <div className="text-right">
              <Button
                size="sm"
                variant="outline"
                disabled={recheck.isPending}
                onClick={() => recheck.mutate(row.original.id)}
              >
                <RefreshCw data-icon="inline-start" /> Check now
              </Button>
            </div>
          ) : null,
      },
    ],
    [recheck],
  );
  return (
    <>
      <div className="flex flex-wrap gap-3">
        <div className="w-44">
          <OptionSelect
            value={filter.status}
            onValueChange={(status) => setFilter({ ...filter, status })}
            options={statusOptions}
          />
        </div>
        <div className="w-44">
          <OptionSelect
            value={filter.environment}
            onValueChange={(environment) => setFilter({ ...filter, environment })}
            options={environmentOptions}
          />
        </div>
        <div className="w-48">
          <OptionSelect
            value={filter.source}
            onValueChange={(source) => setFilter({ ...filter, source })}
            options={sourceOptions}
          />
        </div>
        <Input
          className="w-72"
          placeholder="Payment id or provider reference"
          value={reference}
          onChange={(e) => setReference(e.target.value)}
        />
      </div>
      {payments.isPending ? (
        <Skeleton className="h-40" />
      ) : payments.isError ? (
        <Failed error={payments.error} />
      ) : (
        <DataTable
          columns={columns}
          data={payments.rows}
          server={payments.paging}
          empty={<Nothing title="No payments" description="No payment matches these filters." />}
        />
      )}
      <PaymentDetailSheet paymentId={openId} detail={detail.data} onClose={() => setOpenId(null)} />
    </>
  );
}

/* ----------------------------------------------------------------- Webhooks */

export function WebhooksControl() {
  const queryClient = useQueryClient();
  const endpoints = useQuery({
    queryKey: ["admin", "webhooks", "endpoints"],
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/webhooks/endpoints")),
  });
  const failed = useQuery({
    queryKey: ["admin", "webhooks", "failed"],
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/webhooks/failed-deliveries")),
  });
  const redeliver = useMutation({
    mutationFn: async (id: string) =>
      ensureOk(
        await browserApi.POST("/v1/admin/webhooks/deliveries/{delivery_id}/redeliver", {
          params: { path: { delivery_id: id } },
        }),
      ),
    onSuccess: () => {
      toast.success("Delivery queued again");
      queryClient.invalidateQueries({ queryKey: ["admin", "webhooks"] });
    },
    onError: (e) => toast.error(e.message),
  });
  const endpointColumns = useMemo<ColumnDef<Endpoint, unknown>[]>(
    () => [
      {
        accessorKey: "url",
        header: "Endpoint",
        cell: ({ row }) => (
          <span className="font-mono text-code break-all">{row.original.url}</span>
        ),
      },
      {
        accessorKey: "organization_name",
        header: "Organisation",
        cell: ({ row }) => orgLink(row.original.organization_id, row.original.organization_name),
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => (
          <StatusText tone={row.original.status === "active" ? "on" : "off"}>
            {row.original.status === "active" ? "Active" : "Disabled"}
          </StatusText>
        ),
      },
      { accessorKey: "deliveries_7d", header: "Sent (7 days)", meta: { numeric: true } },
      {
        id: "rate",
        header: "Delivered",
        meta: { numeric: true },
        cell: ({ row }) =>
          percent(row.original.delivered_7d, row.original.delivered_7d + row.original.failed_7d),
      },
      { accessorKey: "failed_7d", header: "Failed", meta: { numeric: true } },
      { accessorKey: "pending", header: "Retrying", meta: { numeric: true } },
    ],
    [],
  );
  const failedColumns = useMemo<ColumnDef<FailedDelivery, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Created",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.created_at)}
          </span>
        ),
      },
      { accessorKey: "organization_name", header: "Organisation" },
      {
        accessorKey: "event_type",
        header: "Event",
        cell: ({ row }) => <code className="font-mono text-code">{row.original.event_type}</code>,
      },
      {
        accessorKey: "last_error",
        header: "Last error",
        cell: ({ row }) => (
          <span className="line-clamp-2 max-w-md text-muted-foreground">
            {row.original.last_status_code ? `HTTP ${row.original.last_status_code} · ` : ""}
            {row.original.last_error ?? "—"}
          </span>
        ),
      },
      { accessorKey: "attempts", header: "Attempts", meta: { numeric: true } },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) => (
          <div className="text-right">
            <Button
              size="sm"
              variant="outline"
              disabled={redeliver.isPending}
              onClick={() => redeliver.mutate(row.original.id)}
            >
              <RotateCcw data-icon="inline-start" /> Send again
            </Button>
          </div>
        ),
      },
    ],
    [redeliver],
  );
  return (
    <>
      <Section title="Endpoints" description="Delivery over the last 7 days, worst first.">
        {endpoints.isPending ? (
          <Skeleton className="h-32" />
        ) : endpoints.isError ? (
          <Failed error={endpoints.error} />
        ) : (
          <DataTable
            columns={endpointColumns}
            data={endpoints.data}
            empty={
              <Nothing title="No webhook endpoints" description="No developer has added one yet." />
            }
          />
        )}
      </Section>
      <Section
        title="Failed deliveries"
        description="Deliveries that gave up after every retry. Sending again uses the same event id, so receivers can ignore duplicates."
      >
        {failed.isPending ? (
          <Skeleton className="h-24" />
        ) : failed.isError ? (
          <Failed error={failed.error} />
        ) : (
          <DataTable
            columns={failedColumns}
            data={failed.data}
            empty={
              <Nothing
                title="No failed deliveries"
                description="Every delivery succeeded or is still being retried."
              />
            }
          />
        )}
      </Section>
    </>
  );
}

/* ------------------------------------------------------------ Notifications */

export function NotificationsControl() {
  const overview = useQuery({
    queryKey: ["admin", "notifications"],
    refetchInterval: 30_000,
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/notifications")),
  });
  const columns = useMemo<ColumnDef<FailedMessage, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Created",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.created_at)}
          </span>
        ),
      },
      { accessorKey: "organization_name", header: "Organisation" },
      {
        accessorKey: "channel",
        header: "Channel",
        cell: ({ row }) => (row.original.channel === "sms" ? "SMS" : "Email"),
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        accessorKey: "failure_reason",
        header: "Reason",
        cell: ({ row }) => (
          <span className="text-muted-foreground">{row.original.failure_reason ?? "—"}</span>
        ),
      },
      { accessorKey: "attempts", header: "Attempts", meta: { numeric: true } },
    ],
    [],
  );
  if (overview.isPending) return <Skeleton className="h-40" />;
  if (overview.isError) return <Failed error={overview.error} />;
  const { stats, recent_failures, connections } = overview.data;
  return (
    <>
      <Section title="Last 7 days" description="Messages by their current status.">
        {stats.length === 0 ? (
          <Nothing
            title="No messages in the last 7 days"
            description="Figures appear once organisations send SMS or email."
          />
        ) : (
          stats.map((s) => (
            <div key={`${s.channel}-${s.environment}`} className="grid gap-2">
              <div className="flex items-center gap-2 text-ui font-medium">
                {s.channel === "sms" ? "SMS" : "Email"}{" "}
                <EnvironmentBadge environment={s.environment} />
              </div>
              <KpiRow
                items={[
                  { label: "Messages", value: s.total },
                  {
                    label: "Delivered",
                    value: s.delivered,
                    footnote: s.channel === "email" ? "Email has no delivery reports" : undefined,
                  },
                  { label: "Accepted, no report yet", value: s.sent },
                  { label: "Waiting to send", value: s.queued },
                  { label: "Failed (refunded)", value: s.failed },
                ]}
              />
            </div>
          ))
        )}
      </Section>
      <Section title="Providers">
        <ConnectionsTable connections={connections} />
      </Section>
      <Section title="Recent failures">
        <DataTable
          columns={columns}
          data={recent_failures}
          empty={
            <Nothing
              title="No failed messages"
              description="Every message was accepted by its provider."
            />
          }
        />
      </Section>
    </>
  );
}

/* ------------------------------------------------------------------ Credits */

export function CreditsControl() {
  const overview = useQuery({
    queryKey: ["admin", "credits"],
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/credits")),
  });
  const columns = useMemo<ColumnDef<Purchase, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Date",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.created_at)}
          </span>
        ),
      },
      { accessorKey: "organization_name", header: "Organisation" },
      {
        accessorKey: "credits",
        header: "Bundle",
        cell: ({ row }) =>
          `${row.original.credits.toLocaleString("en-UG")} ${row.original.kind === "sms" ? "SMS" : "email"}`,
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        accessorKey: "amount_minor",
        header: "Price",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.amount_minor} />,
      },
      {
        accessorKey: "payment_status",
        header: "Payment",
        cell: ({ row }) => (
          <TransactionStatusBadge status={badgeStatus(row.original.payment_status)} />
        ),
      },
    ],
    [],
  );
  if (overview.isPending) return <Skeleton className="h-40" />;
  if (overview.isError) return <Failed error={overview.error} />;
  const { bundles, totals, purchases } = overview.data;
  const live = totals.filter((t) => t.environment === "live");
  return (
    <>
      <Section title="Live">
        <KpiRow
          items={[
            {
              label: "Bundle revenue",
              value: (
                <Amount value={live.reduce((n, t) => n + t.revenue_minor, 0)} size="display" />
              ),
            },
            ...live.map((t) => ({
              label: `${t.kind === "sms" ? "SMS" : "Email"} credits outstanding`,
              value: t.outstanding.toLocaleString("en-UG"),
              footnote: `${t.purchased.toLocaleString("en-UG")} sold · ${t.used.toLocaleString("en-UG")} used`,
            })),
          ]}
        />
      </Section>
      <Section
        title="Bundles on sale"
        description="Prices come from config/credit-bundles.json and change with a new release. They are placeholders until set before launch."
      >
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-5">
          {bundles.map((b) => (
            <div key={b.code} className="grid gap-1 rounded-lg border border-border bg-card p-4">
              <span className="font-mono text-code text-muted-foreground">{b.code}</span>
              <span className="text-ui font-medium">
                {b.credits.toLocaleString("en-UG")} {b.kind === "sms" ? "SMS" : "email"}
              </span>
              <Amount value={b.amount_minor} />
            </div>
          ))}
        </div>
      </Section>
      <Section title="Recent purchases" description="Live and test.">
        <DataTable
          columns={columns}
          data={purchases}
          empty={
            <Nothing
              title="No purchases yet"
              description="Bundles bought by organisations appear here."
            />
          }
        />
      </Section>
    </>
  );
}

/* --------------------------------------------------------------------- Risk */

type Flag = Schemas["RiskFlag"];

const ruleLabel: Record<string, string> = {
  repeated_failures: "Repeated failures",
  prompt_flooding: "Prompt flooding",
  large_payment: "Large payment",
  volume_spike: "Volume spike",
};

const reviewOptions = [
  { value: "open", label: "Open" },
  { value: "confirmed", label: "Confirmed" },
  { value: "dismissed", label: "Dismissed" },
];

export function RiskControl() {
  const queryClient = useQueryClient();
  const [status, setStatus] = useState("open");
  const [reviewing, setReviewing] = useState<Flag | null>(null);
  const [note, setNote] = useState("");
  const risk = useQuery({
    queryKey: ["admin", "risk", status],
    refetchInterval: 60_000,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/risk", {
          params: { query: { status: status as Flag["status"] } },
        }),
      ),
  });
  const review = useMutation({
    mutationFn: async (decision: "confirmed" | "dismissed") =>
      ensureOk(
        await browserApi.POST("/v1/admin/risk/{flag_id}/review", {
          params: { path: { flag_id: reviewing!.id } },
          body: { decision, note },
        }),
      ),
    onSuccess: () => {
      toast.success("Review saved");
      setReviewing(null);
      setNote("");
      queryClient.invalidateQueries({ queryKey: ["admin", "risk"] });
    },
    onError: (e) => toast.error(e.message),
  });
  const columns = useMemo<ColumnDef<Flag, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Raised",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.created_at)}
          </span>
        ),
      },
      {
        accessorKey: "rule",
        header: "Signal",
        cell: ({ row }) => ruleLabel[row.original.rule] ?? row.original.rule,
      },
      { accessorKey: "summary", header: "What happened" },
      {
        accessorKey: "organization_name",
        header: "Organisation",
        cell: ({ row }) =>
          row.original.organization_id && row.original.organization_name ? (
            orgLink(row.original.organization_id, row.original.organization_name)
          ) : (
            <span className="text-muted-foreground">Several</span>
          ),
      },
      {
        accessorKey: "payer",
        header: "Payer",
        cell: ({ row }) => <span className="font-mono text-code">{row.original.payer ?? "—"}</span>,
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        id: "review",
        enableSorting: false,
        header: () => <span className="sr-only">Review</span>,
        cell: ({ row }) =>
          row.original.status === "open" ? (
            <div className="text-right">
              <Button size="sm" variant="outline" onClick={() => setReviewing(row.original)}>
                Review
              </Button>
            </div>
          ) : (
            <span className="text-caption text-muted-foreground">
              {row.original.reviewed_by_name} · {row.original.review_note}
            </span>
          ),
      },
    ],
    [],
  );
  const rules = risk.data?.rules;
  return (
    <>
      {rules ? (
        <div className="grid gap-4 lg:grid-cols-[minmax(0,14rem)_1fr]">
          <KpiRow items={[{ label: "Open flags", value: risk.data!.open }]} />
          <dl className="grid gap-3 rounded-lg border border-border bg-card p-4 text-ui sm:grid-cols-2">
            <div>
              <dt className="text-caption text-muted-foreground">Repeated failures</dt>
              <dd>
                {rules.repeated_failures.count} failed or expired payments from one number in{" "}
                {rules.repeated_failures.window_minutes} minutes
              </dd>
            </div>
            <div>
              <dt className="text-caption text-muted-foreground">Prompt flooding</dt>
              <dd>
                {rules.prompt_flooding.count} requests to one number in{" "}
                {rules.prompt_flooding.window_minutes} minutes
              </dd>
            </div>
            <div>
              <dt className="text-caption text-muted-foreground">Large payment</dt>
              <dd>
                One live payment of <Amount value={rules.large_payment.amount_minor} /> or more
              </dd>
            </div>
            <div>
              <dt className="text-caption text-muted-foreground">Volume spike</dt>
              <dd>
                Today over {rules.volume_spike.multiple}× the 30-day daily average, and over{" "}
                <Amount value={rules.volume_spike.min_amount_minor} />
              </dd>
            </div>
          </dl>
        </div>
      ) : null}
      <p className="text-ui text-muted-foreground">
        The worker checks every 5 minutes. Thresholds come from config/risk-rules.json. Flags never
        block payments, but an open or confirmed flag pauses that organisation&apos;s payouts in
        that environment until it is dismissed. To stop an organisation, suspend it from its page.
      </p>
      <div className="w-44">
        <OptionSelect value={status} onValueChange={setStatus} options={reviewOptions} />
      </div>
      {risk.isPending ? (
        <Skeleton className="h-40" />
      ) : risk.isError ? (
        <Failed error={risk.error} />
      ) : (
        <DataTable
          columns={columns}
          data={risk.data.flags}
          empty={
            <Nothing
              title={status === "open" ? "Nothing to review" : "No flags"}
              description="Flags appear when a payment pattern crosses one of the thresholds above."
            />
          }
        />
      )}
      <Dialog open={reviewing !== null} onOpenChange={(o) => !o && setReviewing(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{reviewing ? ruleLabel[reviewing.rule] : ""}</DialogTitle>
            <DialogDescription>{reviewing?.summary}</DialogDescription>
          </DialogHeader>
          <Field>
            <FieldLabel htmlFor="risk-note">What you found or did</FieldLabel>
            <Textarea
              id="risk-note"
              rows={3}
              maxLength={500}
              value={note}
              onChange={(e) => setNote(e.target.value)}
            />
          </Field>
          <DialogFooter>
            <Button
              variant="outline"
              disabled={review.isPending || note.trim().length < 3}
              onClick={() => review.mutate("dismissed")}
            >
              Dismiss
            </Button>
            <Button
              disabled={review.isPending || note.trim().length < 3}
              onClick={() => review.mutate("confirmed")}
            >
              Confirm
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
