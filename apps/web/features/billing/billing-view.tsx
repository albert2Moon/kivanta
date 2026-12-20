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
import { PageHeader } from "@/components/kivanta/page-header";
import { StatusText } from "@/components/kivanta/status-text";
import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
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
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { badgeStatus } from "@/features/payments/transactions-view";
import { browserApi } from "@/lib/api/browser";
import { formatDate, formatDateTimeEat } from "@/lib/format";

type Invoice = Schemas["BillingInvoice"];
type ControlInvoice = Schemas["ControlBillingInvoice"];

export const invoiceNumber = (n: number) => `KV-${String(n).padStart(6, "0")}`;

async function ensureOk(result: { error?: unknown; response: Response }) {
  if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
}

function InvoiceState({ invoice }: { invoice: Invoice }) {
  if (invoice.status === "paid") return <StatusText tone="on">Paid</StatusText>;
  if (invoice.status === "void") return <StatusText tone="off">Void</StatusText>;
  if (invoice.overdue) return <StatusText tone="blocked">Overdue</StatusText>;
  return <StatusText tone="off">Open</StatusText>;
}

const period = (i: Invoice) => `${formatDate(i.period_start)} – ${formatDate(i.period_end)}`;

/* ------------------------------------------------------------- Organisation */

export function BillingView({ settingsHref }: { settingsHref: Route }) {
  const { organization } = useActiveMembership();
  const canManage = useCan("billing.manage");
  const queryClient = useQueryClient();
  const key = ["organizations", organization.id, "billing"];
  const billing = useQuery({
    queryKey: key,
    refetchInterval: (q) =>
      q.state.data?.invoices.some((i) => ["created", "pending"].includes(i.payment_status ?? ""))
        ? 4000
        : false,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/billing", {
          params: { path: { organization_id: organization.id } },
        }),
      ),
  });
  const choose = useMutation({
    mutationFn: async (plan: string) =>
      unwrap(
        await browserApi.PUT("/v1/organizations/{organization_id}/billing/subscription", {
          params: { path: { organization_id: organization.id } },
          body: { plan },
        }),
      ),
    onSuccess: (data) => {
      queryClient.setQueryData(key, data);
      toast.success("Plan saved");
    },
    onError: (e) => toast.error(e.message),
  });
  const cancel = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.DELETE("/v1/organizations/{organization_id}/billing/subscription", {
          params: { path: { organization_id: organization.id } },
        }),
      ),
    onSuccess: (data) => {
      queryClient.setQueryData(key, data);
      toast.success("Plan cancelled");
    },
    onError: (e) => toast.error(e.message),
  });
  const [paying, setPaying] = useState<Invoice | null>(null);
  const [cancelling, setCancelling] = useState(false);

  const columns = useMemo<ColumnDef<Invoice, unknown>[]>(
    () => [
      {
        accessorKey: "number",
        header: "Invoice",
        cell: ({ row }) => (
          <span className="font-mono text-code">{invoiceNumber(row.original.number)}</span>
        ),
      },
      { id: "period", header: "Period", cell: ({ row }) => period(row.original) },
      { accessorKey: "plan_name", header: "Plan" },
      {
        accessorKey: "due_date",
        header: "Due",
        cell: ({ row }) => formatDate(row.original.due_date),
      },
      {
        accessorKey: "amount_minor",
        header: "Amount",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.amount_minor} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <InvoiceState invoice={row.original} />,
      },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) => {
          const i = row.original;
          if (i.status !== "open") return null;
          if (["created", "pending"].includes(i.payment_status ?? ""))
            return (
              <div className="text-right">
                <TransactionStatusBadge status={badgeStatus(i.payment_status!)} />
              </div>
            );
          return canManage ? (
            <div className="text-right">
              <Button size="sm" onClick={() => setPaying(i)}>
                Pay
              </Button>
            </div>
          ) : null;
        },
      },
    ],
    [canManage],
  );

  if (billing.isPending) return <Skeleton className="h-60" />;
  if (billing.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{billing.error.message}</AlertDescription>
      </Alert>
    );
  const { plans, subscription, billed, invoices, hold, hold_after_days } = billing.data;
  const overdue = invoices.filter((i) => i.overdue);
  const active = subscription?.status === "active" ? subscription.plan_code : null;
  const owed = invoices.filter((i) => i.status === "open").reduce((n, i) => n + i.amount_minor, 0);

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Billing"
        description="Your Kivanta plan and the invoices for it. Plans are billed per calendar month and paid with MTN Mobile Money."
        actions={
          active && canManage ? (
            <Button variant="outline" onClick={() => setCancelling(true)}>
              Cancel plan
            </Button>
          ) : null
        }
      />
      {hold ? (
        <Alert variant="destructive">
          <AlertTitle>Live payments are paused</AlertTitle>
          <AlertDescription>
            Invoice {invoiceNumber(hold.invoice_number)} is more than {hold_after_days} days
            overdue, so new live payments have been paused since {formatDateTimeEat(hold.since)}.
            Pay it below and they resume as soon as MTN confirms the payment. Test mode keeps
            working.
          </AlertDescription>
        </Alert>
      ) : overdue.length > 0 ? (
        <Alert>
          <AlertTitle>
            {overdue.length === 1
              ? "An invoice is overdue"
              : `${overdue.length} invoices are overdue`}
          </AlertTitle>
          <AlertDescription>
            Live payments are paused if an invoice is still unpaid {hold_after_days} days after its
            due date. Test mode is never paused.
          </AlertDescription>
        </Alert>
      ) : null}
      {billed ? null : (
        <Alert>
          <AlertTitle>No charges in test mode</AlertTitle>
          <AlertDescription>
            You can choose a plan now. Invoices start once your organisation is verified, from the
            day it goes live.{" "}
            <Link className="underline" href={settingsHref}>
              Verification
            </Link>
          </AlertDescription>
        </Alert>
      )}
      {invoices.length > 0 ? (
        <KpiRow
          items={[
            { label: "Current plan", value: plans.find((p) => p.code === active)?.name ?? "None" },
            { label: "To pay", value: <Amount value={owed} size="display" /> },
          ]}
        />
      ) : null}
      <section className="grid gap-3">
        <h2 className="text-heading">Plans</h2>
        <div className="grid gap-4 md:grid-cols-3">
          {plans.map((plan) => (
            <Card key={plan.code}>
              <CardHeader>
                <CardTitle>{plan.name}</CardTitle>
                <CardDescription>{plan.description}</CardDescription>
              </CardHeader>
              <CardContent className="grid gap-4">
                <div>
                  <Amount value={plan.monthly_amount_minor ?? 0} size="heading" />
                  <span className="text-ui text-muted-foreground"> per month</span>
                </div>
                <ul className="grid gap-1 text-ui">
                  <li>Kivanta&apos;s SMS and email templates</li>
                  {plan.features?.includes("custom_message_templates") ? (
                    <li>Your own message templates</li>
                  ) : null}
                </ul>
                {active === plan.code ? (
                  <StatusText tone="on">Your plan</StatusText>
                ) : (
                  <div>
                    <Button
                      variant="outline"
                      disabled={!canManage || choose.isPending}
                      onClick={() => choose.mutate(plan.code)}
                    >
                      {active ? "Switch to this plan" : "Choose"}
                    </Button>
                  </div>
                )}
              </CardContent>
            </Card>
          ))}
        </div>
        {active ? (
          <p className="text-caption text-muted-foreground">
            A switched plan applies from your next monthly invoice.
          </p>
        ) : null}
      </section>
      <section className="grid gap-3">
        <h2 className="text-heading">Invoices</h2>
        <DataTable
          columns={columns}
          data={invoices}
          empty={
            <Empty className="border border-border">
              <EmptyHeader>
                <EmptyTitle>No invoices</EmptyTitle>
                <EmptyDescription>
                  {billed
                    ? "Choose a plan to get your first invoice."
                    : "Invoices start once your organisation is verified."}
                </EmptyDescription>
              </EmptyHeader>
            </Empty>
          }
        />
      </section>
      {paying ? <PayDialog invoice={paying} onClose={() => setPaying(null)} /> : null}
      <AlertDialog open={cancelling} onOpenChange={setCancelling}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Cancel your plan?</AlertDialogTitle>
            <AlertDialogDescription>
              No further invoices will be issued. Invoices already issued still need paying.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep plan</AlertDialogCancel>
            <AlertDialogAction onClick={() => cancel.mutate()}>Cancel plan</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

function PayDialog({ invoice, onClose }: { invoice: Invoice; onClose: () => void }) {
  const { organization } = useActiveMembership();
  const queryClient = useQueryClient();
  const [phone, setPhone] = useState("");
  const [idem] = useState(() => crypto.randomUUID());
  const [error, setError] = useState<string | null>(null);
  const pay = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST(
          "/v1/organizations/{organization_id}/billing/invoices/{invoice_id}/pay",
          {
            params: { path: { organization_id: organization.id, invoice_id: invoice.id } },
            headers: { "Idempotency-Key": idem },
            body: { phone },
          },
        ),
      ),
  });
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      await pay.mutateAsync();
      toast.success("Approve the payment on your phone");
      void queryClient.invalidateQueries({
        queryKey: ["organizations", organization.id, "billing"],
      });
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "The payment couldn't be started.");
    }
  };
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Pay {invoiceNumber(invoice.number)}</DialogTitle>
          <DialogDescription>
            <Amount value={invoice.amount_minor} /> for {period(invoice)}. The invoice is marked
            paid once MTN confirms the payment.
          </DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <Field>
              <FieldLabel htmlFor="bill-phone">Pay from</FieldLabel>
              <Input
                id="bill-phone"
                type="tel"
                value={phone}
                onChange={(e) => setPhone(e.target.value)}
                placeholder="0772 123 456"
              />
              <FieldDescription>An MTN Mobile Money number.</FieldDescription>
            </Field>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" disabled={pay.isPending}>
                {pay.isPending ? <Spinner data-icon="inline-start" /> : null}
                Send payment request
              </Button>
            </DialogFooter>
          </FieldGroup>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/* ------------------------------------------------------------------ Control */

export function ControlBilling() {
  const holdColumns = useMemo<ColumnDef<Schemas["ControlHold"], unknown>[]>(
    () => [
      {
        accessorKey: "organization_name",
        header: "Organisation",
        cell: ({ row }) => (
          <Link
            href={`/admin/organizations/${row.original.organization_id}` as Route}
            className="hover:text-primary hover:underline"
          >
            {row.original.organization_name}
          </Link>
        ),
      },
      {
        accessorKey: "invoice_number",
        header: "Invoice",
        cell: ({ row }) => (
          <span className="font-mono text-code">{invoiceNumber(row.original.invoice_number)}</span>
        ),
      },
      {
        accessorKey: "amount_minor",
        header: "Amount",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.amount_minor} />,
      },
      {
        accessorKey: "due_date",
        header: "Due",
        cell: ({ row }) => formatDate(row.original.due_date),
      },
      {
        accessorKey: "since",
        header: "Paused since",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.since)}
          </span>
        ),
      },
    ],
    [],
  );
  const queryClient = useQueryClient();
  const billing = useQuery({
    queryKey: ["admin", "billing"],
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/billing")),
  });
  const [voiding, setVoiding] = useState<ControlInvoice | null>(null);
  const [reason, setReason] = useState("");
  const voidInvoice = useMutation({
    mutationFn: async (id: string) =>
      ensureOk(
        await browserApi.POST("/v1/admin/billing/invoices/{invoice_id}/void", {
          params: { path: { invoice_id: id } },
          body: { reason },
        }),
      ),
    onSuccess: () => {
      toast.success("Invoice voided");
      setVoiding(null);
      setReason("");
      queryClient.invalidateQueries({ queryKey: ["admin", "billing"] });
    },
    onError: (e) => toast.error(e.message),
  });
  const columns = useMemo<ColumnDef<ControlInvoice, unknown>[]>(
    () => [
      {
        accessorKey: "number",
        header: "Invoice",
        cell: ({ row }) => (
          <span className="font-mono text-code">{invoiceNumber(row.original.number)}</span>
        ),
      },
      {
        accessorKey: "organization_name",
        header: "Organisation",
        cell: ({ row }) => (
          <Link
            href={`/admin/organizations/${row.original.organization_id}` as Route}
            className="hover:text-primary hover:underline"
          >
            {row.original.organization_name}
          </Link>
        ),
      },
      { id: "period", header: "Period", cell: ({ row }) => period(row.original) },
      { accessorKey: "plan_name", header: "Plan" },
      {
        accessorKey: "amount_minor",
        header: "Amount",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.amount_minor} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <InvoiceState invoice={row.original} />,
      },
      {
        accessorKey: "created_at",
        header: "Issued",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.created_at)}
          </span>
        ),
      },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) =>
          row.original.status === "open" ? (
            <div className="text-right">
              <Button size="sm" variant="outline" onClick={() => setVoiding(row.original)}>
                Void
              </Button>
            </div>
          ) : null,
      },
    ],
    [],
  );
  if (billing.isPending) return <Skeleton className="h-60" />;
  if (billing.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{billing.error.message}</AlertDescription>
      </Alert>
    );
  const b = billing.data;
  return (
    <>
      <KpiRow
        items={[
          {
            label: "Paid this month",
            value: <Amount value={b.paid_this_month_minor} size="display" />,
          },
          { label: "Open", value: <Amount value={b.open_minor} size="display" /> },
          { label: "Overdue", value: <Amount value={b.overdue_minor} size="display" /> },
          {
            label: "Active plans",
            value: b.subscriptions.reduce((n, s) => n + s.active, 0),
          },
        ]}
      />
      <section className="grid gap-3">
        <div>
          <h2 className="text-heading">Plans</h2>
          <p className="text-ui text-muted-foreground">
            Prices come from config/billing-plans.json and change with a new release. They are
            placeholders until set before launch.
          </p>
        </div>
        <div className="grid gap-4 md:grid-cols-3">
          {b.plans.map((p) => (
            <Card key={p.code}>
              <CardHeader>
                <CardTitle>{p.name}</CardTitle>
                <CardDescription>
                  {b.subscriptions.find((s) => s.plan_code === p.code)?.active ?? 0} active
                </CardDescription>
              </CardHeader>
              <CardContent>
                {p.monthly_amount_minor == null ? (
                  "Set per organisation"
                ) : (
                  <>
                    <Amount value={p.monthly_amount_minor} /> per month
                  </>
                )}
              </CardContent>
            </Card>
          ))}
        </div>
      </section>
      <section className="grid gap-3">
        <div>
          <h2 className="text-heading">Live payments paused</h2>
          <p className="text-ui text-muted-foreground">
            Organisations with an invoice more than {b.hold_after_days} days overdue. They can still
            pay Kivanta and use test mode; the pause lifts when the invoice is paid or voided.
          </p>
        </div>
        <DataTable
          columns={holdColumns}
          data={b.holds}
          empty={
            <Empty className="border border-border bg-card">
              <EmptyHeader>
                <EmptyTitle>No organisation is paused</EmptyTitle>
                <EmptyDescription>
                  Every invoice is within {b.hold_after_days} days of its due date.
                </EmptyDescription>
              </EmptyHeader>
            </Empty>
          }
        />
      </section>
      <section className="grid gap-3">
        <h2 className="text-heading">Invoices</h2>
        <DataTable
          columns={columns}
          data={b.invoices}
          empty={
            <Empty className="border border-border bg-card">
              <EmptyHeader>
                <EmptyTitle>No invoices yet</EmptyTitle>
                <EmptyDescription>
                  Invoices are issued for verified organisations with a plan.
                </EmptyDescription>
              </EmptyHeader>
            </Empty>
          }
        />
      </section>
      <Dialog open={voiding !== null} onOpenChange={(o) => !o && setVoiding(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Void {voiding ? invoiceNumber(voiding.number) : ""}</DialogTitle>
            <DialogDescription>
              The organisation no longer owes it. The reason is shown to them and recorded in the
              audit log.
            </DialogDescription>
          </DialogHeader>
          <Field>
            <FieldLabel htmlFor="void-reason">Reason</FieldLabel>
            <Input
              id="void-reason"
              maxLength={300}
              value={reason}
              onChange={(e) => setReason(e.target.value)}
            />
          </Field>
          <DialogFooter>
            <Button variant="outline" onClick={() => setVoiding(null)}>
              Cancel
            </Button>
            <Button
              variant="destructive"
              disabled={voidInvoice.isPending || reason.trim().length < 3}
              onClick={() => voiding && voidInvoice.mutate(voiding.id)}
            >
              Void invoice
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
