"use client";

import type { Payment } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { Receipt } from "lucide-react";
import Link from "next/link";
import { useMemo, useState } from "react";

import { DataTable } from "@/components/kivanta/data-table";
import { KpiRow } from "@/components/kivanta/kpi-row";
import { OptionSelect } from "@/components/kivanta/option-select";
import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Skeleton } from "@/components/ui/skeleton";
import {
  useBranches,
  useBusinessPayment,
  useBusinessPayments,
  usePaymentSummary,
} from "@/features/business-payments/queries";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { RefundApprovals, RefundForm } from "@/features/payments/refunds";
import { PaymentDetailSheet, badgeStatus } from "@/features/payments/transactions-view";
import { formatDateTime } from "@/lib/format";

const sourceLabel: Record<string, string> = {
  dashboard: "Request",
  payment_link: "Payment link",
  api: "API",
};

/** Collected today, success rate and awaiting approval (design system: business KPIs). */
export function PaymentKpis({ organizationId }: { organizationId: string }) {
  const summary = usePaymentSummary(organizationId);
  if (!summary.data) return <Skeleton className="h-24" />;
  const s = summary.data;
  const rate = s.finished_7d > 0 ? Math.round((s.succeeded_7d / s.finished_7d) * 100) : null;
  return (
    <KpiRow
      items={[
        {
          label: "Collected today",
          value: <Amount value={s.collected_today_minor} size="display" />,
          footnote: `${s.succeeded_today} successful payment${s.succeeded_today === 1 ? "" : "s"}`,
        },
        {
          label: "Success rate",
          value: rate === null ? "—" : `${rate}%`,
          footnote: "Last 7 days, finished payments",
        },
        {
          label: "Awaiting approval",
          value: s.awaiting_approval,
          footnote: "Prompts not yet approved",
        },
      ]}
    />
  );
}

export function BusinessTransactionsView() {
  const { organization } = useActiveMembership();
  const verified = organization.verification_status === "verified";
  const canRefund = useCan("refunds.manage");
  const branches = useBranches(organization.id);
  const [filter, setFilter] = useState({ branch: "all", status: "all" });
  const [openId, setOpenId] = useState<string | null>(null);
  const payments = useBusinessPayments(organization.id, filter);
  const detail = useBusinessPayment(organization.id, openId);
  const branchName = useMemo(
    () => new Map(branches.data?.map((b) => [b.id, b.name]) ?? []),
    [branches.data],
  );

  const columns = useMemo<ColumnDef<Payment, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Date",
        cell: ({ row }) => (
          <span className="text-muted-foreground">{formatDateTime(row.original.created_at)}</span>
        ),
      },
      {
        accessorKey: "description",
        header: "Description",
        cell: ({ row }) => (
          <Button variant="link" className="h-auto p-0" onClick={() => setOpenId(row.original.id)}>
            {row.original.description}
          </Button>
        ),
      },
      {
        accessorKey: "payer",
        header: "Customer",
        cell: ({ row }) => <span className="font-mono text-code">{row.original.payer}</span>,
      },
      {
        id: "branch",
        accessorFn: (p) => (p.branch_id ? (branchName.get(p.branch_id) ?? "") : ""),
        header: "Branch",
        cell: ({ getValue }) => (
          <span className="text-muted-foreground">{(getValue() as string) || "—"}</span>
        ),
      },
      {
        accessorKey: "source",
        header: "Via",
        cell: ({ row }) => (
          <span className="text-muted-foreground">{sourceLabel[row.original.source]}</span>
        ),
      },
      {
        id: "amount",
        accessorFn: (p) => p.amount.amount_minor,
        header: "Amount",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.amount.amount_minor} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <TransactionStatusBadge status={badgeStatus(row.original.status)} />,
      },
    ],
    [branchName],
  );

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Transactions"
        label={verified ? undefined : <TestDataLabel />}
        description="Payments you requested and payments made through your links and QR codes."
        actions={
          <Button render={<Link href="/dashboard/business/payments" />} nativeButton={false}>
            Request a payment
          </Button>
        }
      />
      <PaymentKpis organizationId={organization.id} />
      <RefundApprovals organizationId={organization.id} canDecide={canRefund} />
      <div className="flex flex-wrap gap-3">
        {branches.data && branches.data.length > 0 ? (
          <div className="w-56">
            <OptionSelect
              id="branch-filter"
              value={filter.branch}
              onValueChange={(branch) => setFilter({ ...filter, branch })}
              options={[
                { value: "all", label: "All branches" },
                ...branches.data.map((b) => ({ value: b.id, label: b.name })),
              ]}
            />
          </div>
        ) : null}
        <div className="w-48">
          <OptionSelect
            id="status-filter"
            value={filter.status}
            onValueChange={(status) => setFilter({ ...filter, status })}
            options={[
              { value: "all", label: "All statuses" },
              { value: "succeeded", label: "Successful" },
              { value: "pending", label: "Pending" },
              { value: "failed", label: "Failed" },
              { value: "expired", label: "Expired" },
            ]}
          />
        </div>
      </div>
      {payments.isPending ? (
        <Skeleton className="h-40" />
      ) : payments.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{payments.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={payments.rows}
          server={payments.paging}
          density="comfortable"
          filterPlaceholder="Search transactions"
          empty={
            <Empty className="border border-border">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Receipt />
                </EmptyMedia>
                <EmptyTitle>No transactions</EmptyTitle>
                <EmptyDescription>
                  Request a payment, or share a payment link or branch QR code.
                </EmptyDescription>
              </EmptyHeader>
              <EmptyContent>
                <Button render={<Link href="/dashboard/business/payments" />} nativeButton={false}>
                  Request a payment
                </Button>
              </EmptyContent>
            </Empty>
          }
        />
      )}
      <PaymentDetailSheet
        paymentId={openId}
        detail={detail.data}
        onClose={() => setOpenId(null)}
        refundAction={
          canRefund && detail.data ? (
            <RefundForm
              key={detail.data.payment.id}
              organizationId={organization.id}
              payment={detail.data.payment}
              refunds={detail.data.refunds}
            />
          ) : null
        }
      />
    </div>
  );
}
