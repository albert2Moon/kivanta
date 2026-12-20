"use client";

import type { CreditBundle, CreditPurchase, CreditTransaction } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { KpiRow } from "@/components/kivanta/kpi-row";
import { PageHeader } from "@/components/kivanta/page-header";
import { StatusText, sentenceCase } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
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
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import {
  useBuyBundle,
  useCreditHistory,
  useCreditPurchase,
  useCreditPurchases,
  useCredits,
} from "@/features/notifications/queries";
import { ProjectCreditsSection } from "@/features/notifications/project-credits";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { badgeStatus } from "@/features/payments/transactions-view";
import { formatDateTime } from "@/lib/format";

const kindLabel = (kind: string) => (kind === "sms" ? "SMS" : "Email");
const count = (n: number) => n.toLocaleString("en-UG");

export function CreditsView({
  title,
  description,
  showProjects = false,
}: {
  title: string;
  description: string;
  showProjects?: boolean;
}) {
  const { organization } = useActiveMembership();
  const canBuy = useCan("credits.manage");
  const credits = useCredits(organization.id);
  const test = credits.data?.balances.environment === "sandbox";
  const [buying, setBuying] = useState<CreditBundle | null>(null);

  return (
    <div className="grid gap-6">
      <PageHeader
        title={title}
        label={test ? <TestDataLabel /> : undefined}
        description={description}
      />
      {test ? (
        <Alert>
          <AlertTitle>Test mode</AlertTitle>
          <AlertDescription>
            Until your organisation is verified, bundles are paid in the network sandboxes and test
            credits only send through the SMS provider&apos;s simulator. Test email only goes to
            members of your team.
          </AlertDescription>
        </Alert>
      ) : null}
      {credits.isPending ? (
        <Skeleton className="h-24" />
      ) : credits.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{credits.error.message}</AlertDescription>
        </Alert>
      ) : (
        <>
          <KpiRow
            items={[
              {
                label: "SMS credits",
                value: count(credits.data.balances.sms),
                footnote:
                  credits.data.balances.sms_included > 0
                    ? `Includes ${count(credits.data.balances.sms_included)} from your plan, used first and gone at month end`
                    : "One per SMS segment (160 characters)",
              },
              {
                label: "Email credits",
                value: count(credits.data.balances.email),
                footnote: "One per email",
              },
            ]}
          />
          <section className="grid gap-3">
            <h2 className="text-heading">Bundles</h2>
            <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
              {credits.data.bundles.map((bundle) => (
                <Card key={bundle.code}>
                  <CardHeader>
                    <CardTitle>
                      {count(bundle.credits)} {kindLabel(bundle.kind)}
                    </CardTitle>
                    <CardDescription>
                      <Amount value={bundle.amount_minor} />
                    </CardDescription>
                  </CardHeader>
                  <CardContent>
                    <Button variant="outline" disabled={!canBuy} onClick={() => setBuying(bundle)}>
                      Buy
                    </Button>
                  </CardContent>
                </Card>
              ))}
            </div>
          </section>
        </>
      )}
      {showProjects ? <ProjectCreditsSection /> : null}
      <Purchases />
      <History />
      {buying ? <BuyDialog bundle={buying} onClose={() => setBuying(null)} /> : null}
    </div>
  );
}

const outcomeText: Record<string, string> = {
  created: "Sending the payment request to your phone…",
  pending: "Approve the payment on your phone with your mobile money PIN.",
  succeeded: "Paid. The credits have been added.",
  failed: "The payment failed. No credits were added.",
  expired: "The payment wasn't approved in time. No credits were added.",
  cancelled: "The payment was cancelled.",
};

function BuyDialog({ bundle, onClose }: { bundle: CreditBundle; onClose: () => void }) {
  const { organization } = useActiveMembership();
  const buy = useBuyBundle(organization.id);
  const [phone, setPhone] = useState("");
  const [key] = useState(() => crypto.randomUUID());
  const [error, setError] = useState<string | null>(null);
  const [purchaseId, setPurchaseId] = useState<string | null>(null);
  const purchase = useCreditPurchase(organization.id, purchaseId).data;

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      const created = await buy.mutateAsync({ key, bundle: bundle.code, phone });
      setPurchaseId(created.id);
      toast.success("Payment request sent to your phone");
    } catch (err) {
      setError(err instanceof Error ? err.message : "The purchase couldn't be started.");
    }
  };

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            Buy {count(bundle.credits)} {kindLabel(bundle.kind)} credits
          </DialogTitle>
          <DialogDescription>
            Pay <Amount value={bundle.amount_minor} /> with MTN Mobile Money or Airtel Money.
            Credits are added once the network confirms the payment.
          </DialogDescription>
        </DialogHeader>
        {purchase ? (
          <div className="grid gap-3">
            <div className="flex items-center justify-between">
              <Amount value={purchase.amount_minor} size="heading" />
              <TransactionStatusBadge status={badgeStatus(purchase.payment_status)} />
            </div>
            <p className="text-ui text-muted-foreground">
              {purchase.payment_failure_message ?? outcomeText[purchase.payment_status]}
            </p>
            <DialogFooter>
              <Button variant="outline" onClick={onClose}>
                Close
              </Button>
            </DialogFooter>
          </div>
        ) : (
          <form onSubmit={submit} noValidate>
            <FieldGroup>
              {error ? (
                <Alert variant="destructive">
                  <AlertDescription>{error}</AlertDescription>
                </Alert>
              ) : null}
              <Field>
                <FieldLabel htmlFor="bundle-phone">Pay from</FieldLabel>
                <Input
                  id="bundle-phone"
                  type="tel"
                  value={phone}
                  onChange={(e) => setPhone(e.target.value)}
                  placeholder="0772 123 456"
                />
                <FieldDescription>An MTN Mobile Money or Airtel Money number.</FieldDescription>
              </Field>
              <DialogFooter>
                <Button type="button" variant="outline" onClick={onClose}>
                  Cancel
                </Button>
                <Button type="submit" disabled={buy.isPending}>
                  {buy.isPending ? <Spinner data-icon="inline-start" /> : null}
                  Send payment request
                </Button>
              </DialogFooter>
            </FieldGroup>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}

function Purchases() {
  const { organization } = useActiveMembership();
  const purchases = useCreditPurchases(organization.id);
  const columns = useMemo<ColumnDef<CreditPurchase, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Date",
        cell: ({ row }) => formatDateTime(row.original.created_at),
      },
      {
        accessorKey: "credits",
        header: "Bundle",
        cell: ({ row }) => `${count(row.original.credits)} ${kindLabel(row.original.kind)}`,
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
      {
        accessorKey: "status",
        header: "Credits",
        cell: ({ row }) => (
          <StatusText tone={row.original.status === "credited" ? "on" : "off"}>
            {row.original.status === "credited" ? "Added" : "Not added"}
          </StatusText>
        ),
      },
    ],
    [],
  );
  if (!purchases.data || purchases.data.length === 0) return null;
  return (
    <section className="grid gap-3">
      <h2 className="text-heading">Purchases</h2>
      <DataTable columns={columns} data={purchases.data} />
    </section>
  );
}

const reasonLabel: Record<string, string> = {
  purchase: "Bundle bought",
  message: "Message sent",
  refund: "Refund for a message not sent",
  allocate: "Set aside for a project",
  return: "Returned from a project",
};

function History() {
  const { organization } = useActiveMembership();
  const history = useCreditHistory(organization.id);
  const columns = useMemo<ColumnDef<CreditTransaction, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Date",
        cell: ({ row }) => formatDateTime(row.original.created_at),
      },
      {
        accessorKey: "reason",
        header: "What",
        cell: ({ row }) => reasonLabel[row.original.reason] ?? sentenceCase(row.original.reason),
      },
      {
        accessorKey: "kind",
        header: "Credits",
        cell: ({ row }) => kindLabel(row.original.kind),
      },
      {
        accessorKey: "delta",
        header: "Change",
        meta: { numeric: true },
        cell: ({ row }) => (
          <span className="font-mono tabular-nums">
            {row.original.delta > 0 ? "+" : "−"}
            {count(Math.abs(row.original.delta))}
          </span>
        ),
      },
    ],
    [],
  );
  if (!history.data || history.data.length === 0) return null;
  return (
    <section className="grid gap-3">
      <h2 className="text-heading">Usage history</h2>
      <DataTable columns={columns} data={history.data} />
    </section>
  );
}
