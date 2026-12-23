"use client";

import type { Payment, PaymentDetail } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { Receipt } from "lucide-react";
import { useMemo, useState } from "react";

import { DataTable } from "@/components/kivanta/data-table";
import { OptionSelect } from "@/components/kivanta/option-select";
import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import {
  Amount,
  TransactionStatusBadge,
  type TransactionStatus,
} from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { EnvironmentBadge } from "@/features/organizations/status";
import { ProjectPicker } from "@/features/payments/project-picker";
import { usePaymentDetail, usePayments } from "@/features/payments/queries";
import { RefundApprovals, RefundForm, RefundList } from "@/features/payments/refunds";
import { useProjects } from "@/features/projects/queries";
import { formatDateTime } from "@/lib/format";

/** The API says `succeeded`; the design system's badge says "Successful". */
export function badgeStatus(status: Payment["status"]): TransactionStatus {
  return status === "succeeded" ? "successful" : status;
}

const evidenceLabel: Record<string, string> = {
  internal: "Kivanta",
  provider_status_query: "Confirmed with the provider",
  provider_callback: "Provider callback",
};

export function TransactionsView() {
  const { organization } = useActiveMembership();
  const canRefund = useCan("refunds.manage");
  const projects = useProjects(organization.id);
  const [projectId, setProjectId] = useState<string>("");
  const [environment, setEnvironment] = useState("all");
  const [openId, setOpenId] = useState<string | null>(null);
  const activeProject = projectId || projects.data?.[0]?.id;
  const payments = usePayments(activeProject, environment);

  const columns = useMemo<ColumnDef<Payment, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Created",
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
        header: "Payer",
        cell: ({ row }) => <span className="font-mono text-code">{row.original.payer}</span>,
      },
      {
        id: "amount",
        accessorFn: (p) => p.amount.amount_minor,
        header: "Amount",
        meta: { numeric: true },
        cell: ({ row }) => (
          <Amount
            value={row.original.amount.amount_minor}
            currency={row.original.amount.currency}
          />
        ),
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <TransactionStatusBadge status={badgeStatus(row.original.status)} />,
      },
    ],
    [],
  );

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Transactions"
        label={<TestDataLabel />}
        description="Payments requested with your API keys. A payment is only marked successful once the provider confirms it."
      />
      <RefundApprovals organizationId={organization.id} canDecide={canRefund} />
      {projects.data && projects.data.length > 0 ? (
        <div className="flex flex-wrap gap-3">
          <div className="w-64">
            <ProjectPicker
              projects={projects.data}
              value={activeProject ?? ""}
              onValueChange={setProjectId}
            />
          </div>
          <div className="w-40">
            <OptionSelect
              id="environment"
              value={environment}
              onValueChange={setEnvironment}
              options={[
                { value: "all", label: "All environments" },
                { value: "sandbox", label: "Test" },
                { value: "live", label: "Live" },
              ]}
            />
          </div>
        </div>
      ) : null}
      {projects.isPending || (activeProject && payments.isPending) ? (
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
          filterPlaceholder="Search payments"
          empty={
            <Empty className="border border-border">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Receipt />
                </EmptyMedia>
                <EmptyTitle>No payments yet</EmptyTitle>
                <EmptyDescription>
                  Request one with <code className="font-mono text-code">POST /v1/payments</code>{" "}
                  and a test key. The quick start shows how.
                </EmptyDescription>
              </EmptyHeader>
            </Empty>
          }
        />
      )}
      {activeProject ? (
        <PaymentSheet
          projectId={activeProject}
          paymentId={openId}
          onClose={() => setOpenId(null)}
        />
      ) : null}
    </div>
  );
}

function PaymentSheet({
  projectId,
  paymentId,
  onClose,
}: {
  projectId: string;
  paymentId: string | null;
  onClose: () => void;
}) {
  const { organization } = useActiveMembership();
  const canRefund = useCan("refunds.manage");
  const detail = usePaymentDetail(projectId, paymentId);
  return (
    <PaymentDetailSheet
      paymentId={paymentId}
      detail={detail.data}
      onClose={onClose}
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
  );
}

/** A payment's figures and status history, in a side sheet. */
export function PaymentDetailSheet({
  paymentId,
  detail,
  onClose,
  refundAction,
}: {
  paymentId: string | null;
  detail: PaymentDetail | undefined;
  onClose: () => void;
  /** Shown under the figures, e.g. the refund form for owners and admins. */
  refundAction?: React.ReactNode;
}) {
  const payment = detail?.payment;
  return (
    <Sheet open={paymentId !== null} onOpenChange={(o) => !o && onClose()}>
      <SheetContent className="overflow-y-auto">
        <SheetHeader>
          <SheetTitle>{payment?.description ?? "Payment"}</SheetTitle>
          <SheetDescription className="font-mono text-code break-all">{paymentId}</SheetDescription>
        </SheetHeader>
        {payment ? (
          <div className="grid gap-6 px-4 pb-6">
            <div className="flex items-center justify-between">
              <Amount
                value={payment.amount.amount_minor}
                currency={payment.amount.currency}
                size="heading"
              />
              <TransactionStatusBadge status={badgeStatus(payment.status)} />
            </div>
            <dl className="grid grid-cols-2 gap-4 text-ui">
              <div>
                <dt className="text-caption text-muted-foreground">Payer</dt>
                <dd className="font-mono text-code">{payment.payer}</dd>
              </div>
              <div>
                <dt className="text-caption text-muted-foreground">Environment</dt>
                <dd>
                  <EnvironmentBadge environment={payment.environment} />
                </dd>
              </div>
              <div>
                <dt className="text-caption text-muted-foreground">Provider reference</dt>
                <dd className="font-mono text-code break-all">
                  {payment.provider_reference ?? "—"}
                </dd>
              </div>
              <div>
                <dt className="text-caption text-muted-foreground">Failure reason</dt>
                <dd>
                  {payment.failure_message ?? "—"}
                  {payment.failure_reason ? (
                    <span className="block font-mono text-code text-muted-foreground">
                      {payment.failure_reason}
                    </span>
                  ) : null}
                </dd>
              </div>
            </dl>
            {refundAction}
            <RefundList refunds={detail?.refunds ?? []} />
            <section className="grid gap-2">
              <h3 className="text-heading">History</h3>
              <ol className="grid gap-3 border-l border-border pl-4">
                {detail?.events.map((e, i) => (
                  <li key={i} className="grid gap-0.5">
                    <TransactionStatusBadge status={badgeStatus(e.to_status)} />
                    <span className="text-caption text-muted-foreground">
                      {formatDateTime(e.created_at)} · {evidenceLabel[e.evidence] ?? e.evidence}
                      {e.detail ? ` (${e.detail.replace(/_/g, " ")})` : ""}
                    </span>
                  </li>
                ))}
              </ol>
            </section>
          </div>
        ) : (
          <Skeleton className="mx-4 h-40" />
        )}
      </SheetContent>
    </Sheet>
  );
}
