"use client";

import { ApiRequestError, type Schemas, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { ColumnDef } from "@tanstack/react-table";
import type { Route } from "next";
import Link from "next/link";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { KpiRow } from "@/components/kivanta/kpi-row";
import { OptionSelect } from "@/components/kivanta/option-select";
import { StatusText } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import {
  Amount,
  TransactionStatusBadge,
  type TransactionStatus,
} from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { Textarea } from "@/components/ui/textarea";
import { EnvironmentBadge } from "@/features/organizations/status";
import { useWorkColumn } from "@/features/admin/casework";
import { browserApi } from "@/lib/api/browser";
import { formatDate, formatDateTimeEat } from "@/lib/format";

type Payout = Schemas["ControlPayout"];
type Refund = Schemas["ControlRefund"];

/** What the settle dialog is settling. */
type Settling = { kind: "payout" | "refund"; id: string; summary: React.ReactNode };
type PlatformBalance = Schemas["PlatformBalance"];
type Paused = Schemas["PausedOrganization"];
type Run = Schemas["ReconciliationRun"];
type Check = Schemas["Check"];
type Environment = PlatformBalance["environment"];

async function ensureOk(result: { error?: unknown; response: Response }) {
  if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
}

function describe(err: unknown) {
  if (err instanceof ApiRequestError && err.details.length > 0) {
    return err.details.map((d) => d.message).join(" ");
  }
  return err instanceof Error ? err.message : "Something went wrong. Try again.";
}

function Failed({ error }: { error: Error }) {
  return (
    <Alert variant="destructive">
      <AlertDescription>{error.message}</AlertDescription>
    </Alert>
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

function Section({
  title,
  description,
  children,
}: {
  title: string;
  description?: React.ReactNode;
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

const orgLink = (id: string, name: string) => (
  <Link href={`/admin/organizations/${id}` as Route} className="hover:text-primary hover:underline">
    {name}
  </Link>
);

const payoutStatus: Record<Payout["status"], TransactionStatus> = {
  queued: "pending",
  submitted: "processing",
  succeeded: "successful",
  failed: "failed",
  review: "pending",
};

const statusOptions = [
  { value: "all", label: "All statuses" },
  { value: "queued", label: "Queued" },
  { value: "submitted", label: "With the network" },
  { value: "succeeded", label: "Paid" },
  { value: "failed", label: "Not paid" },
  { value: "review", label: "Under review" },
];
const environmentOptions = [
  { value: "all", label: "Both environments" },
  { value: "live", label: "Live" },
  { value: "sandbox", label: "Test" },
];

/* ---------------------------------------------------------------- Payouts */

function PlatformBalances({ balances }: { balances: PlatformBalance[] }) {
  const row = (b: PlatformBalance) => [
    { label: "Held", value: <Amount value={b.held_minor} size="display" /> },
    { label: "Available", value: <Amount value={b.available_minor} size="display" /> },
    { label: "On its way", value: <Amount value={b.in_payout_minor} size="display" /> },
    { label: "Paid out", value: <Amount value={b.paid_out_minor} size="display" /> },
    { label: "Kivanta fees", value: <Amount value={b.fees_minor} size="display" /> },
  ];
  return (
    <>
      {balances.map((b) => (
        <section key={b.environment} className="grid gap-3">
          <div className="flex items-center gap-2">
            <h2 className="text-heading">{b.environment === "live" ? "Live" : "Test"}</h2>
            {b.environment === "sandbox" ? <TestDataLabel>No real money</TestDataLabel> : null}
          </div>
          <KpiRow items={row(b)} />
        </section>
      ))}
    </>
  );
}

function usePayoutColumns(actions?: (p: Payout) => React.ReactNode) {
  return useMemo<ColumnDef<Payout, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Started",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.created_at)}
          </span>
        ),
      },
      {
        accessorKey: "organization_name",
        header: "Payee",
        cell: ({ row }) => (
          <div className="grid">
            {orgLink(row.original.organization_id, row.original.organization_name)}
            {row.original.project_name ? (
              <span className="text-caption text-muted-foreground">
                {row.original.project_name}
              </span>
            ) : null}
          </div>
        ),
      },
      {
        accessorKey: "number",
        header: "To",
        cell: ({ row }) => (
          <div className="grid">
            <span className="font-mono text-code">{row.original.number}</span>
            <span className="text-caption text-muted-foreground">{row.original.account_name}</span>
          </div>
        ),
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        accessorKey: "amount_minor",
        header: "From balance",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.amount_minor} />,
      },
      {
        accessorKey: "sent_minor",
        header: "Sent",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.sent_minor} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => (
          <div className="grid gap-0.5">
            <TransactionStatusBadge status={payoutStatus[row.original.status]} />
            <span className="text-caption text-muted-foreground">
              {row.original.status === "review"
                ? `Under review · ${row.original.attempts} tries`
                : row.original.status === "failed"
                  ? row.original.failure_reason
                  : (row.original.provider_reference ??
                    (row.original.trigger === "scheduled" ? "Daily" : "Requested"))}
            </span>
          </div>
        ),
      },
      ...(actions
        ? [
            {
              id: "actions",
              enableSorting: false,
              header: () => <span className="sr-only">Actions</span>,
              cell: ({ row }: { row: { original: Payout } }) => (
                <div className="flex justify-end gap-2">{actions(row.original)}</div>
              ),
            } satisfies ColumnDef<Payout, unknown>,
          ]
        : []),
    ],
    [actions],
  );
}

function ResolveDialog({ target, onClose }: { target: Settling | null; onClose: () => void }) {
  const queryClient = useQueryClient();
  const [decision, setDecision] = useState<"paid" | "failed">("paid");
  const [reference, setReference] = useState("");
  const [note, setNote] = useState("");
  const [error, setError] = useState<string | null>(null);
  const resolve = useMutation({
    mutationFn: async () => {
      const body = {
        decision,
        note,
        provider_reference: decision === "paid" ? reference : undefined,
      };
      return ensureOk(
        target!.kind === "payout"
          ? await browserApi.POST("/v1/admin/payouts/{payout_id}/resolve", {
              params: { path: { payout_id: target!.id } },
              body,
            })
          : await browserApi.POST("/v1/admin/refunds/{refund_id}/resolve", {
              params: { path: { refund_id: target!.id } },
              body,
            }),
      );
    },
    onSuccess: async () => {
      toast.success(decision === "paid" ? "Marked paid" : "Money returned to the balance");
      await queryClient.invalidateQueries({
        queryKey: ["admin", target!.kind === "payout" ? "payouts" : "refunds"],
      });
      onClose();
    },
    onError: (e) => setError(describe(e)),
  });
  return (
    <Dialog
      open={target !== null}
      onOpenChange={(o) => {
        if (!o) {
          setError(null);
          setReference("");
          setNote("");
          setDecision("paid");
          onClose();
        }
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Settle {target?.kind ?? "payout"}</DialogTitle>
          <DialogDescription>
            {target ? (
              <>
                {target.summary} The network (MTN or Airtel) has no record of it under
                Kivanta&apos;s reference. Check its partner portal or statement first, then record
                what it shows.
              </>
            ) : null}
          </DialogDescription>
        </DialogHeader>
        <form
          noValidate
          className="grid gap-4"
          onSubmit={(e) => {
            e.preventDefault();
            setError(null);
            resolve.mutate();
          }}
        >
          {error ? (
            <Alert variant="destructive">
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          ) : null}
          <Field>
            <FieldLabel>What the network&apos;s records show</FieldLabel>
            <OptionSelect
              value={decision}
              onValueChange={(v) => setDecision(v as "paid" | "failed")}
              options={[
                { value: "paid", label: "The money arrived" },
                { value: "failed", label: "Nothing was sent" },
              ]}
            />
            <FieldDescription>
              {target?.kind === "refund"
                ? decision === "paid"
                  ? "The refund is marked done on the invoice."
                  : "The money goes back to the business, which can decide again."
                : decision === "paid"
                  ? "The payout is marked paid and the owners are emailed."
                  : "The money goes back to the payee's available balance and the owners are emailed."}
            </FieldDescription>
          </Field>
          {decision === "paid" ? (
            <Field>
              <FieldLabel htmlFor="resolve-reference">Network transaction id</FieldLabel>
              <Input
                id="resolve-reference"
                value={reference}
                onChange={(e) => setReference(e.target.value)}
                className="font-mono"
                autoComplete="off"
              />
            </Field>
          ) : null}
          <Field>
            <FieldLabel htmlFor="resolve-note">What you checked</FieldLabel>
            <Textarea
              id="resolve-note"
              value={note}
              onChange={(e) => setNote(e.target.value)}
              placeholder="e.g. Found on the statement for 18 Dec"
            />
            <FieldDescription>Kept in the audit log.</FieldDescription>
          </Field>
          <DialogFooter>
            <Button type="submit" disabled={resolve.isPending}>
              {resolve.isPending ? <Spinner data-icon="inline-start" /> : null}
              Settle {target?.kind ?? "payout"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function PausedTable({ paused }: { paused: Paused[] }) {
  const queryClient = useQueryClient();
  const resume = useMutation({
    mutationFn: async (id: string) =>
      ensureOk(
        await browserApi.POST("/v1/admin/organizations/{organization_id}/payouts/resume", {
          params: { path: { organization_id: id } },
        }),
      ),
    onSuccess: async () => {
      toast.success("Payouts resumed");
      await queryClient.invalidateQueries({ queryKey: ["admin", "payouts"] });
    },
    onError: (e) => toast.error(describe(e)),
  });
  const columns = useMemo<ColumnDef<Paused, unknown>[]>(
    () => [
      {
        accessorKey: "organization_name",
        header: "Organisation",
        cell: ({ row }) => orgLink(row.original.organization_id, row.original.organization_name),
      },
      { accessorKey: "reason", header: "Reason" },
      {
        accessorKey: "paused_at",
        header: "Paused",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.paused_at)}
            {row.original.paused_by_name ? ` by ${row.original.paused_by_name}` : ""}
          </span>
        ),
      },
      {
        id: "resume",
        enableSorting: false,
        header: () => <span className="sr-only">Resume</span>,
        cell: ({ row }) => (
          <div className="text-right">
            <Button
              size="sm"
              variant="outline"
              disabled={resume.isPending}
              onClick={() => resume.mutate(row.original.organization_id)}
            >
              Resume payouts
            </Button>
          </div>
        ),
      },
    ],
    [resume],
  );
  return (
    <DataTable
      columns={columns}
      data={paused}
      empty={
        <Nothing
          title="No paused organisations"
          description="Every organisation's payouts are running."
        />
      }
    />
  );
}

const refundStatus: Record<string, TransactionStatus> = {
  awaiting_approval: "pending",
  rejected: "cancelled",
  queued: "pending",
  submitted: "processing",
  succeeded: "successful",
  failed: "failed",
  review: "pending",
};

const refundId = (r: Refund) => r.id;
const refundTitle = (r: Refund) => `Refund from ${r.organization_name}`;
const payoutId = (p: Payout) => p.id;
const payoutTitle = (p: Payout) => `Payout to ${p.organization_name}`;

function RefundsTable({ onSettle }: { onSettle: (s: Settling) => void }) {
  const queryClient = useQueryClient();
  const work = useWorkColumn<Refund>({ target: "refund", idOf: refundId, titleOf: refundTitle });
  const refunds = useQuery({
    queryKey: ["admin", "refunds"],
    refetchInterval: 30_000,
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/refunds")),
  });
  const recheck = useMutation({
    mutationFn: async (id: string) =>
      unwrap(
        await browserApi.POST("/v1/admin/refunds/{refund_id}/recheck", {
          params: { path: { refund_id: id } },
        }),
      ),
    onSuccess: async (r) => {
      toast.success(
        r.status === "succeeded"
          ? "The network confirmed it: refund done"
          : r.status === "failed"
            ? "The network says it failed: money returned to the business"
            : "The network still has no record of it",
      );
      await queryClient.invalidateQueries({ queryKey: ["admin", "refunds"] });
    },
    onError: (e) => toast.error(describe(e)),
  });
  const columns = useMemo<ColumnDef<Refund>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Asked",
        cell: ({ row }) => formatDateTimeEat(row.original.created_at),
      },
      {
        accessorKey: "organization_name",
        header: "Organisation",
        cell: ({ row }) => (
          <span className="flex items-center gap-2">
            {orgLink(row.original.organization_id, row.original.organization_name)}
            {row.original.environment === "sandbox" ? <TestDataLabel /> : null}
          </span>
        ),
      },
      {
        accessorKey: "invoice_number",
        header: "For",
        cell: ({ row }) =>
          row.original.invoice_number != null
            ? `INV-${String(row.original.invoice_number).padStart(4, "0")}`
            : "Payment refund",
      },
      {
        accessorKey: "msisdn",
        header: "To",
        cell: ({ row }) => <span className="amount">{row.original.msisdn}</span>,
      },
      {
        accessorKey: "amount_minor",
        header: () => <div className="text-right">Amount</div>,
        cell: ({ row }) => (
          <div className="text-right">
            <Amount value={row.original.amount_minor} />
          </div>
        ),
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => (
          <div className="grid gap-0.5">
            <TransactionStatusBadge status={refundStatus[row.original.status] ?? "pending"} />
            <span className="text-caption text-muted-foreground">
              {row.original.status === "review"
                ? `Under review · ${row.original.attempts} tries`
                : (row.original.failure_reason ?? row.original.provider_reference ?? "")}
            </span>
          </div>
        ),
      },
      work.column as ColumnDef<Refund>,
      {
        id: "actions",
        header: "",
        cell: ({ row }) =>
          row.original.status === "review" ? (
            <div className="flex justify-end gap-2">
              <Button
                size="sm"
                variant="outline"
                disabled={recheck.isPending}
                onClick={() => recheck.mutate(row.original.id)}
              >
                Ask the network again
              </Button>
              <Button
                size="sm"
                onClick={() =>
                  onSettle({
                    kind: "refund",
                    id: row.original.id,
                    summary: (
                      <>
                        <Amount value={row.original.amount_minor} /> back to {row.original.msisdn}{" "}
                        for {row.original.organization_name}.
                      </>
                    ),
                  })
                }
              >
                Settle
              </Button>
            </div>
          ) : null,
      },
    ],
    [recheck, onSettle, work.column],
  );
  if (refunds.isPending) return <Skeleton className="h-32" />;
  if (refunds.isError) return <Failed error={refunds.error} />;
  return (
    <>
      <DataTable
        columns={columns}
        data={refunds.data}
        empty={<Nothing title="No refunds" description="No business has refunded a payment yet." />}
      />
      {work.sheet}
    </>
  );
}

export function PayoutsControl() {
  const queryClient = useQueryClient();
  const [status, setStatus] = useState("all");
  const [environment, setEnvironment] = useState("all");
  const [settling, setSettling] = useState<Settling | null>(null);
  const overview = useQuery({
    queryKey: ["admin", "payouts", status, environment],
    refetchInterval: 30_000,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/payouts", {
          params: {
            query: {
              status: status === "all" ? undefined : (status as Payout["status"]),
              environment: environment === "all" ? undefined : (environment as Environment),
            },
          },
        }),
      ),
  });
  const recheck = useMutation({
    mutationFn: async (id: string) =>
      unwrap(
        await browserApi.POST("/v1/admin/payouts/{payout_id}/recheck", {
          params: { path: { payout_id: id } },
        }),
      ),
    onSuccess: async (r) => {
      toast.success(
        r.status === "succeeded"
          ? "The network confirmed it: marked paid"
          : r.status === "failed"
            ? "The network says it failed: money returned to the balance"
            : "The network still has no record of it",
      );
      await queryClient.invalidateQueries({ queryKey: ["admin", "payouts"] });
    },
    onError: (e) => toast.error(describe(e)),
  });
  const reviewColumns = usePayoutColumns(
    useMemo(
      () =>
        function ReviewActions(p: Payout) {
          return (
            <>
              <Button
                size="sm"
                variant="outline"
                disabled={recheck.isPending}
                onClick={() => recheck.mutate(p.id)}
              >
                Ask the network again
              </Button>
              <Button
                size="sm"
                onClick={() =>
                  setSettling({
                    kind: "payout",
                    id: p.id,
                    summary: (
                      <>
                        <Amount value={p.sent_minor} /> to {p.number} ({p.account_name}) for{" "}
                        {p.organization_name}.
                      </>
                    ),
                  })
                }
              >
                Settle
              </Button>
            </>
          );
        },
      [recheck],
    ),
  );
  const payoutWork = useWorkColumn<Payout>({
    target: "payout",
    idOf: payoutId,
    titleOf: payoutTitle,
  });
  const reviewWithWork = useMemo(
    () => [...reviewColumns.slice(0, -1), payoutWork.column, ...reviewColumns.slice(-1)],
    [reviewColumns, payoutWork.column],
  );
  const allColumns = usePayoutColumns();
  if (overview.isPending) return <Skeleton className="h-60" />;
  if (overview.isError) return <Failed error={overview.error} />;
  const data = overview.data;
  return (
    <>
      <PlatformBalances balances={data.balances} />
      <Section
        title="Under review"
        description="Payouts the network (MTN or Airtel) had no record of after 5 tries. Their money stays set aside until settled."
      >
        <DataTable
          columns={reviewWithWork}
          data={data.review}
          empty={
            <Nothing
              title="Nothing to review"
              description="Every payout has a final answer from its network."
            />
          }
        />
      </Section>
      <Section
        title="Paused organisations"
        description="Pause an organisation from its page. Payouts already with the network still finish."
      >
        <PausedTable paused={data.paused} />
      </Section>
      <Section title="All payouts">
        <div className="flex flex-wrap gap-3">
          <div className="w-44">
            <OptionSelect value={status} onValueChange={setStatus} options={statusOptions} />
          </div>
          <div className="w-48">
            <OptionSelect
              value={environment}
              onValueChange={setEnvironment}
              options={environmentOptions}
            />
          </div>
        </div>
        <DataTable
          columns={allColumns}
          data={data.payouts}
          empty={<Nothing title="No payouts" description="None match these filters." />}
        />
      </Section>
      <Section
        title="Refunds"
        description="Money businesses sent back to payers, from payment refunds and late invoice payments. Those under review come first."
      >
        <RefundsTable onSettle={setSettling} />
      </Section>
      <ResolveDialog target={settling} onClose={() => setSettling(null)} />
      {payoutWork.sheet}
    </>
  );
}

/* ------------------------------------------------- Organisation pause card */

export function OrganizationPayoutsPause({ organizationId }: { organizationId: string }) {
  const queryClient = useQueryClient();
  const key = ["admin", "payouts", "organization", organizationId];
  const overview = useQuery({
    queryKey: key,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/payouts", {
          params: { query: { organization_id: organizationId } },
        }),
      ),
  });
  const [open, setOpen] = useState(false);
  const [reason, setReason] = useState("");
  const [error, setError] = useState<string | null>(null);
  const refresh = () => queryClient.invalidateQueries({ queryKey: ["admin", "payouts"] });
  const pause = useMutation({
    mutationFn: async () =>
      ensureOk(
        await browserApi.POST("/v1/admin/organizations/{organization_id}/payouts/pause", {
          params: { path: { organization_id: organizationId } },
          body: { reason },
        }),
      ),
    onSuccess: async () => {
      toast.success("Payouts paused");
      setOpen(false);
      setReason("");
      await refresh();
    },
    onError: (e) => setError(describe(e)),
  });
  const resume = useMutation({
    mutationFn: async () =>
      ensureOk(
        await browserApi.POST("/v1/admin/organizations/{organization_id}/payouts/resume", {
          params: { path: { organization_id: organizationId } },
        }),
      ),
    onSuccess: async () => {
      toast.success("Payouts resumed");
      await refresh();
    },
    onError: (e) => toast.error(describe(e)),
  });
  if (overview.isPending) return <Skeleton className="h-28" />;
  if (overview.isError) return <Failed error={overview.error} />;
  const paused = overview.data.paused[0];
  const recent = overview.data.payouts.slice(0, 3);
  return (
    <Card>
      <CardHeader>
        <CardTitle>Payouts</CardTitle>
        <CardDescription>
          {paused
            ? `Paused ${formatDateTimeEat(paused.paused_at)}${paused.paused_by_name ? ` by ${paused.paused_by_name}` : ""}: ${paused.reason}`
            : "Paid out daily, or when an owner asks. Pausing stops new payouts; the owners see the reason."}
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-3">
        {recent.length > 0 ? (
          <ul className="grid gap-1 text-ui">
            {recent.map((p) => (
              <li key={p.id} className="flex flex-wrap items-center gap-2">
                <TransactionStatusBadge status={payoutStatus[p.status]} />
                <Amount value={p.sent_minor} />
                <span className="text-muted-foreground">
                  {formatDateTimeEat(p.created_at)}
                  {p.environment === "sandbox" ? " · test" : ""}
                </span>
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-ui text-muted-foreground">No payouts yet.</p>
        )}
        <div>
          {paused ? (
            <Button variant="outline" disabled={resume.isPending} onClick={() => resume.mutate()}>
              Resume payouts
            </Button>
          ) : (
            <Button variant="outline" onClick={() => setOpen(true)}>
              Pause payouts
            </Button>
          )}
        </div>
      </CardContent>
      <Dialog
        open={open}
        onOpenChange={(o) => {
          setOpen(o);
          setError(null);
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Pause payouts?</DialogTitle>
            <DialogDescription>
              No new payouts start until you resume them. Payments are still collected, and payouts
              already with the network still finish.
            </DialogDescription>
          </DialogHeader>
          <form
            noValidate
            className="grid gap-4"
            onSubmit={(e) => {
              e.preventDefault();
              setError(null);
              pause.mutate();
            }}
          >
            <Field data-invalid={error ? true : undefined}>
              <FieldLabel htmlFor="pause-reason">Reason</FieldLabel>
              <Textarea
                id="pause-reason"
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                aria-invalid={error ? true : undefined}
              />
              {error ? (
                <FieldError>{error}</FieldError>
              ) : (
                <FieldDescription>Shown to the organisation&apos;s owners.</FieldDescription>
              )}
            </Field>
            <DialogFooter>
              <Button type="submit" variant="destructive" disabled={pause.isPending}>
                Pause payouts
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </Card>
  );
}

/* ----------------------------------------------------------- Reconciliation */

const outcomeTone: Record<Check["outcome"], "on" | "off" | "blocked"> = {
  passed: "on",
  failed: "blocked",
  not_checked: "off",
  skipped: "off",
};
const outcomeLabel: Record<Check["outcome"], string> = {
  passed: "Passed",
  failed: "Failed",
  not_checked: "Not checked",
  skipped: "Skipped",
};
const runLabel: Record<Run["status"], string> = {
  matched: "Matched",
  mismatch: "Mismatch",
  incomplete: "Incomplete",
};

function Checks({ checks }: { checks: Check[] }) {
  return (
    <dl className="grid gap-2">
      {checks.map((c) => (
        <div key={c.key} className="grid gap-0.5 sm:grid-cols-[minmax(0,18rem)_7rem_1fr] sm:gap-3">
          <dt className="text-ui">{c.label}</dt>
          <dd>
            <StatusText tone={outcomeTone[c.outcome]}>{outcomeLabel[c.outcome]}</StatusText>
          </dd>
          <dd className="text-ui text-muted-foreground">{c.detail}</dd>
        </div>
      ))}
    </dl>
  );
}

export function ReconciliationControl() {
  const queryClient = useQueryClient();
  const overview = useQuery({
    queryKey: ["admin", "reconciliation"],
    refetchInterval: 60_000,
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/reconciliation")),
  });
  const refresh = () => queryClient.invalidateQueries({ queryKey: ["admin"] });
  const run = useMutation({
    mutationFn: async (environment: Environment) =>
      unwrap(
        await browserApi.POST("/v1/admin/reconciliation/{environment}/run", {
          params: { path: { environment } },
        }),
      ),
    onSuccess: async (r) => {
      if (r.status === "mismatch") toast.error("Mismatch found: payouts paused");
      else if (r.status === "incomplete")
        toast.warning("A network could not be reached for some checks");
      else toast.success("Everything matches");
      await refresh();
    },
    onError: (e) => toast.error(describe(e)),
  });
  const resume = useMutation({
    mutationFn: async (environment: Environment) =>
      ensureOk(
        await browserApi.POST("/v1/admin/reconciliation/{environment}/resume", {
          params: { path: { environment } },
        }),
      ),
    onSuccess: async () => {
      toast.success("Payouts resumed");
      await refresh();
    },
    onError: (e) => toast.error(describe(e)),
  });
  const [openRun, setOpenRun] = useState<string | null>(null);
  if (overview.isPending) return <Skeleton className="h-60" />;
  if (overview.isError) return <Failed error={overview.error} />;
  const { pauses, runs } = overview.data;
  const envName = (e: Environment) => (e === "live" ? "Live" : "Test");
  return (
    <>
      {pauses.map((p) => (
        <Alert key={p.environment} variant="destructive">
          <AlertTitle>{envName(p.environment)} payouts are paused</AlertTitle>
          <AlertDescription>
            <p>
              {p.reason} (since {formatDateTimeEat(p.paused_at)}). Find the cause first; resuming
              lets queued payouts go out.
            </p>
            <Button
              size="sm"
              variant="outline"
              className="mt-2"
              disabled={resume.isPending}
              onClick={() => resume.mutate(p.environment)}
            >
              Resume {envName(p.environment).toLowerCase()} payouts
            </Button>
          </AlertDescription>
        </Alert>
      ))}
      <div className="flex flex-wrap items-center gap-3">
        {(["live", "sandbox"] as const).map((e) => (
          <Button key={e} variant="outline" disabled={run.isPending} onClick={() => run.mutate(e)}>
            {run.isPending && run.variables === e ? <Spinner data-icon="inline-start" /> : null}
            Reconcile {envName(e).toLowerCase()} now
          </Button>
        ))}
        <p className="text-ui text-muted-foreground">
          Runs by itself after 02:00 EAT for the previous day; running now replaces that day&apos;s
          result.
        </p>
      </div>
      {runs.length === 0 ? (
        <Nothing
          title="No runs yet"
          description="The first run happens after 02:00 EAT once MTN or Airtel is set up."
        />
      ) : (
        <div className="grid gap-3">
          {runs.map((r) => (
            <Card key={r.id}>
              <CardHeader>
                <CardTitle className="flex flex-wrap items-center gap-2">
                  {formatDate(r.run_date)}
                  <EnvironmentBadge environment={r.environment} />
                  <StatusText
                    tone={
                      r.status === "mismatch" ? "blocked" : r.status === "matched" ? "on" : "off"
                    }
                  >
                    {runLabel[r.status]}
                  </StatusText>
                </CardTitle>
                <CardDescription>
                  Checked {formatDateTimeEat(r.finished_at)} ·{" "}
                  {r.checks.filter((c) => c.outcome === "passed").length} of {r.checks.length}{" "}
                  checks passed
                </CardDescription>
              </CardHeader>
              <CardContent>
                {openRun === r.id || r.status !== "matched" ? (
                  <Checks checks={r.checks} />
                ) : (
                  <Button size="sm" variant="ghost" onClick={() => setOpenRun(r.id)}>
                    Show checks
                  </Button>
                )}
              </CardContent>
            </Card>
          ))}
        </div>
      )}
    </>
  );
}
