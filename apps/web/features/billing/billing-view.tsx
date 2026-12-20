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

import { featureLabel, feePercent, limitLabel, limitValue } from "./plan-labels";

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
      setConfirming(null);
      if (data.pending_upgrade) {
        // Pay-first: the new plan starts once this invoice is paid.
        setPaying(data.pending_upgrade);
        return;
      }
      toast.success(
        data.plan.pending_plan_code
          ? "Your plan changes on the 1st of next month"
          : `You're on ${data.plan.plan_name}`,
      );
    },
    onError: (e) => {
      if (!(e instanceof ApiRequestError && e.code === "plan_limit_reached"))
        toast.error(e.message);
    },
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
      toast.success("Your plan moves to the free plan on the 1st of next month");
    },
    onError: (e) => toast.error(e.message),
  });
  const dropUpgrade = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.DELETE("/v1/organizations/{organization_id}/billing/upgrade", {
          params: { path: { organization_id: organization.id } },
        }),
      ),
    onSuccess: (data) => {
      queryClient.setQueryData(key, data);
      toast.success("Upgrade cancelled. Your plan stays as it is");
    },
    onError: (e) => toast.error(e.message),
  });
  const [paying, setPaying] = useState<Invoice | null>(null);
  const [confirming, setConfirming] = useState<string | null>(null);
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
            <div className="grid justify-items-end gap-1 text-right">
              <Button size="sm" onClick={() => setPaying(i)}>
                {i.payment_failure_message ? "Try again" : "Pay"}
              </Button>
              {i.payment_failure_message ? (
                <span className="max-w-56 text-caption text-muted-foreground">
                  Last attempt: {i.payment_failure_message}
                </span>
              ) : null}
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
  const { plans, billed, invoices, hold, hold_after_days, plan: current, usage } = billing.data;
  const overdue = invoices.filter((i) => i.overdue);
  const active = current.plan_code;
  const owed = invoices.filter((i) => i.status === "open").reduce((n, i) => n + i.amount_minor, 0);
  const currentPrice = plans.find((p) => p.code === active)?.monthly_amount_minor ?? 0;
  const upgrade = billing.data.pending_upgrade ?? null;
  const upgradeName = upgrade
    ? (plans.find((p) => p.code === upgrade.upgrade_to)?.name ?? upgrade.plan_name)
    : null;
  const pending = current.pending_plan_code
    ? (plans.find((p) => p.code === current.pending_plan_code)?.name ?? current.pending_plan_code)
    : null;

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Billing"
        description="Your Kivanta plan, what it includes and the invoices for it. Plans are billed per calendar month and paid with MTN Mobile Money or Airtel Money."
        actions={
          currentPrice > 0 && canManage && !pending ? (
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
            Pay it below and they resume as soon as the payment is confirmed. Test mode keeps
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
      {upgrade ? (
        <Alert>
          <AlertTitle>{upgradeName} starts once you pay</AlertTitle>
          <AlertDescription>
            Pay <Amount value={upgrade.amount_minor} /> for the rest of this month by{" "}
            {formatDate(upgrade.due_date)} and you move to {upgradeName} as soon as the payment is
            confirmed. Until then you stay on {current.plan_name}.
            {upgrade.payment_failure_message ? (
              <span className="mt-1 block">Last attempt: {upgrade.payment_failure_message}</span>
            ) : null}
            {canManage ? (
              <div className="mt-2 flex flex-wrap gap-2">
                {["created", "pending"].includes(upgrade.payment_status ?? "") ? (
                  <TransactionStatusBadge status={badgeStatus(upgrade.payment_status!)} />
                ) : (
                  <Button size="sm" onClick={() => setPaying(upgrade)}>
                    Pay <Amount value={upgrade.amount_minor} />
                  </Button>
                )}
                <Button
                  size="sm"
                  variant="outline"
                  disabled={dropUpgrade.isPending}
                  onClick={() => dropUpgrade.mutate()}
                >
                  Cancel upgrade
                </Button>
              </div>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {pending ? (
        <Alert>
          <AlertTitle>
            Moving to {pending} on {formatDate(current.pending_from)}
          </AlertTitle>
          <AlertDescription>
            You keep {current.plan_name} until then. Nothing is deleted when the plan changes; you
            can&apos;t add more of anything that is over the new plan&apos;s limits.
            {canManage ? (
              <div className="mt-2">
                <Button
                  size="sm"
                  variant="outline"
                  disabled={choose.isPending}
                  onClick={() => choose.mutate(active)}
                >
                  Keep {current.plan_name}
                </Button>
              </div>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {billing.data.hidden_history ? (
        <Alert>
          <AlertTitle>Some older history is hidden</AlertTitle>
          <AlertDescription>
            Since moving from {billing.data.hidden_history.from_plan_name}, reports, CSV exports and
            request logs only go back as far as {current.plan_name} allows. Nothing has been
            deleted: upgrade before {formatDate(billing.data.hidden_history.until)} to see all of it
            again. After that, request logs older than your plan keeps are removed.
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
      <KpiRow
        items={[
          { label: "Current plan", value: current.plan_name },
          { label: "Collection fee", value: feePercent(current.collection_fee_bps) },
          {
            label: "Per month",
            value: <Amount value={current.monthly_amount_minor} size="display" />,
          },
          { label: "To pay", value: <Amount value={owed} size="display" /> },
        ]}
      />
      <Card>
        <CardHeader>
          <CardTitle>Usage</CardTitle>
          <CardDescription>
            What you use against your plan&apos;s limits. Payments, refunds, customers, reports and
            your balance are never limited.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <dl className="grid gap-x-8 gap-y-4 sm:grid-cols-2 lg:grid-cols-3">
            {usage.map((u) => {
              const full = u.max != null && u.current >= u.max;
              // Newest items over a lowered limit can't be changed until upgrading or archiving.
              const readOnly =
                u.max != null && ["branches", "projects", "team_members"].includes(u.limit)
                  ? Math.max(0, u.current - u.max)
                  : 0;
              return (
                <div key={u.limit}>
                  <dt className="text-caption text-muted-foreground">{limitLabel(u.limit)}</dt>
                  <dd className="mt-0.5 text-ui tabular-nums">
                    {u.current.toLocaleString("en-UG")} of {limitValue(u.max)}
                    {full ? (
                      <>
                        {" "}
                        <StatusText tone="blocked">Full</StatusText>
                      </>
                    ) : null}
                    {readOnly > 0 ? (
                      <span className="block text-caption text-muted-foreground">
                        {readOnly} newest read-only until you upgrade or archive some
                      </span>
                    ) : null}
                  </dd>
                </div>
              );
            })}
          </dl>
          {current.addons.length > 0 ? (
            <div className="mt-6 grid gap-1">
              <h3 className="text-caption text-muted-foreground">Add-ons</h3>
              {current.addons.map((a) => (
                <p key={a.code} className="text-ui">
                  {a.quantity} × {a.name} at <Amount value={a.monthly_amount_minor} /> a month each
                </p>
              ))}
            </div>
          ) : null}
        </CardContent>
      </Card>
      <section className="grid gap-3">
        <h2 className="text-heading">Plans</h2>
        <div className="grid gap-4 md:grid-cols-3">
          {plans.map((plan) => {
            const price = plan.monthly_amount_minor ?? 0;
            const dearer = price > currentPrice;
            return (
              <Card key={plan.code}>
                <CardHeader>
                  <CardTitle>{plan.name}</CardTitle>
                  <CardDescription>{plan.description}</CardDescription>
                </CardHeader>
                <CardContent className="grid gap-4">
                  <div>
                    <Amount value={price} size="heading" />
                    <span className="text-ui text-muted-foreground"> per month</span>
                    <p className="text-caption text-muted-foreground">
                      {feePercent(plan.collection_fee_bps)} per collection
                    </p>
                  </div>
                  <ul className="grid gap-1 text-ui">
                    {Object.entries(plan.limits ?? {})
                      .filter(([k]) =>
                        [
                          "branches",
                          "team_members",
                          "active_payment_links",
                          "invoices_per_month",
                          "included_sms_credits_per_month",
                        ].includes(k),
                      )
                      .map(([k, v]) => (
                        <li key={k}>
                          {limitLabel(k)}: {limitValue(v)}
                        </li>
                      ))}
                    {(plan.features ?? []).map((f) => (
                      <li key={f}>{featureLabel(f)}</li>
                    ))}
                  </ul>
                  {active === plan.code ? (
                    <StatusText tone="on">Your plan</StatusText>
                  ) : current.pending_plan_code === plan.code ? (
                    <StatusText tone="off">From {formatDate(current.pending_from)}</StatusText>
                  ) : upgrade?.upgrade_to === plan.code ? (
                    <StatusText tone="off">Waiting for payment</StatusText>
                  ) : (
                    <div>
                      <Button
                        variant={dearer ? "default" : "outline"}
                        disabled={!canManage || choose.isPending}
                        onClick={() => setConfirming(plan.code)}
                      >
                        {dearer ? "Upgrade" : "Downgrade"}
                      </Button>
                    </div>
                  )}
                </CardContent>
              </Card>
            );
          })}
        </div>
        <p className="text-caption text-muted-foreground">
          {billed
            ? "Upgrades start as soon as you pay for the rest of the month. Downgrades apply from the 1st of next month."
            : "Plan changes are free until your organisation is verified. Downgrades apply from the 1st of next month."}{" "}
          Each payment keeps the fee rate it was created with.
        </p>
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
      {confirming ? (
        <ConfirmPlanDialog
          plan={confirming}
          busy={choose.isPending}
          onConfirm={() => choose.mutate(confirming)}
          onClose={() => setConfirming(null)}
        />
      ) : null}
      {paying ? <PayDialog invoice={paying} onClose={() => setPaying(null)} /> : null}
      <AlertDialog open={cancelling} onOpenChange={setCancelling}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Cancel your plan?</AlertDialogTitle>
            <AlertDialogDescription>
              You move to the free plan on the 1st of next month and keep this plan until then.
              Invoices already issued still need paying.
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

function ConfirmPlanDialog({
  plan,
  busy,
  onConfirm,
  onClose,
}: {
  plan: string;
  busy: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  const { organization } = useActiveMembership();
  const quote = useQuery({
    queryKey: ["organizations", organization.id, "billing", "quote", plan],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/billing/quote", {
          params: { path: { organization_id: organization.id }, query: { plan } },
        }),
      ),
  });
  const q = quote.data;
  const monthly = <Amount value={q?.monthly_amount_minor ?? 0} />;
  let title = "Change plan?";
  let body: React.ReactNode = null;
  let action = "Confirm";
  if (q) {
    if (q.applies === "after_payment") {
      title = `Upgrade to ${q.plan_name}`;
      action = "Continue to payment";
      body = (
        <>
          You pay <Amount value={q.due_now_minor} /> now for the rest of this month, then {monthly}{" "}
          on the 1st of each month. Pay with MTN Mobile Money or Airtel Money: we send a prompt to
          your phone, and {q.plan_name} starts as soon as the payment is confirmed.
        </>
      );
    } else if (q.applies === "next_month") {
      title = `Move to ${q.plan_name}?`;
      body = (
        <>
          You keep your current plan until {formatDate(q.starts_on)}, then pay {monthly} a month.
          Nothing is deleted; you can&apos;t add more of anything over the new plan&apos;s limits.
        </>
      );
    } else {
      title = `Switch to ${q.plan_name}?`;
      action = "Switch now";
      body = q.billed ? (
        <>
          {q.plan_name} starts now with nothing to pay today, then {monthly} a month.
        </>
      ) : (
        <>
          {q.plan_name} starts now. No charge yet: your first invoice comes when your organisation
          is verified, then {monthly} a month.
        </>
      );
    }
  }
  return (
    <AlertDialog open onOpenChange={(o) => !o && onClose()}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          <AlertDialogDescription render={<div />}>
            {quote.isPending ? (
              <Skeleton className="h-10" />
            ) : quote.isError ? (
              quote.error.message
            ) : (
              body
            )}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Not now</AlertDialogCancel>
          <Button disabled={!q || busy} onClick={onConfirm}>
            {busy ? <Spinner data-icon="inline-start" /> : null}
            {action}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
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
            paid once the network confirms the payment.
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
              <FieldDescription>
                An MTN Mobile Money or Airtel Money number. We send a prompt to approve on the
                phone.
              </FieldDescription>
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
