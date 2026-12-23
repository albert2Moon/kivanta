"use client";

import {
  ApiRequestError,
  type OrganizationRefund,
  type Payment,
  type Refund,
  unwrap,
} from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "sonner";

import {
  Amount,
  TransactionStatusBadge,
  type TransactionStatus,
} from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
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
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { browserApi } from "@/lib/api/browser";
import { formatDateTime } from "@/lib/format";

const badge: Record<string, TransactionStatus> = {
  awaiting_approval: "pending",
  queued: "pending",
  submitted: "processing",
  succeeded: "successful",
  failed: "failed",
  review: "pending",
  rejected: "cancelled",
};

const statusNote: Record<string, string> = {
  awaiting_approval: "Waiting for another owner or admin to approve.",
  queued: "On its way to the payer.",
  submitted: "On its way to the payer.",
  review: "Kivanta is confirming it with the network.",
  failed: "The network couldn't send it. The money is back in your balance.",
  rejected: "Not approved. The money is back in your balance.",
};

/** Not counting failed or rejected refunds. */
export function refundedSoFar(refunds: Refund[]): number {
  return refunds
    .filter((r) => r.status !== "failed" && r.status !== "rejected")
    .reduce((sum, r) => sum + r.amount.amount_minor, 0);
}

/** A payment's refunds, for the payment detail sheet. */
export function RefundList({ refunds }: { refunds: Refund[] }) {
  if (refunds.length === 0) return null;
  return (
    <section className="grid gap-2">
      <h3 className="text-heading">Refunds</h3>
      <ul className="grid gap-3">
        {refunds.map((r) => (
          <li key={r.id} className="grid gap-1 rounded-md border border-border p-3">
            <div className="flex items-center justify-between gap-3">
              <Amount value={r.amount.amount_minor} />
              <TransactionStatusBadge status={badge[r.status] ?? "pending"} />
            </div>
            <p className="text-caption text-muted-foreground">
              {formatDateTime(r.created_at)}
              {r.requested_by_name ? ` · by ${r.requested_by_name}` : " · with an API key"}
              {r.decided_by_name
                ? ` · ${r.status === "rejected" ? "rejected" : "approved"} by ${r.decided_by_name}`
                : ""}
            </p>
            {r.reason ? <p className="text-ui">{r.reason}</p> : null}
            {statusNote[r.status] ? (
              <p className="text-caption text-muted-foreground">{statusNote[r.status]}</p>
            ) : null}
            {r.provider_reference ? (
              <p className="font-mono text-code text-muted-foreground">{r.provider_reference}</p>
            ) : null}
          </li>
        ))}
      </ul>
    </section>
  );
}

function newKey() {
  return typeof crypto !== "undefined" && "randomUUID" in crypto
    ? crypto.randomUUID()
    : `${Date.now()}-${Math.random().toString(36).slice(2)}`;
}

/**
 * Refund all or part of a successful payment. Owners and admins only (the
 * API decides); large refunds wait for a second person.
 */
export function RefundForm({
  organizationId,
  payment,
  refunds,
}: {
  organizationId: string;
  payment: Payment;
  refunds: Refund[];
}) {
  const queryClient = useQueryClient();
  const remaining = payment.amount.amount_minor - refundedSoFar(refunds);
  const [open, setOpen] = useState(false);
  const [amount, setAmount] = useState(String(remaining));
  const [reason, setReason] = useState("");
  const [confirm, setConfirm] = useState(false);
  const [key, setKey] = useState(newKey);
  const parsed = Number(amount.replace(/[\s,]/g, ""));
  const valid = Number.isInteger(parsed) && parsed >= 1 && parsed <= remaining;

  const refund = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/organizations/{organization_id}/payments/{payment_id}/refunds", {
          params: {
            path: { organization_id: organizationId, payment_id: payment.id },
            header: { "Idempotency-Key": key },
          },
          body: {
            amount_minor: parsed === remaining ? null : parsed,
            reason: reason.trim() || null,
          },
        }),
      ),
    onSuccess: (r) => {
      toast.success(
        r.status === "awaiting_approval"
          ? "Refund waiting for another owner or admin to approve"
          : "Refund on its way to the payer",
      );
      setOpen(false);
      setReason("");
      setKey(newKey());
      void queryClient.invalidateQueries({ queryKey: ["organizations", organizationId] });
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
    },
    onSettled: () => setConfirm(false),
  });
  const fieldError =
    refund.error instanceof ApiRequestError
      ? refund.error.details.find((d) => d.field === "amount_minor")?.message
      : undefined;

  if (payment.status !== "succeeded" || remaining <= 0) return null;
  if (!open)
    return (
      <div>
        <Button
          variant="outline"
          onClick={() => {
            setAmount(String(remaining));
            setOpen(true);
          }}
        >
          Refund payment
        </Button>
      </div>
    );

  return (
    <section className="grid gap-3 rounded-md border border-border p-4">
      <h3 className="text-heading">Refund this payment</h3>
      <form
        noValidate
        onSubmit={(e) => {
          e.preventDefault();
          if (valid) setConfirm(true);
        }}
      >
        <FieldGroup>
          {refund.isError && !fieldError ? (
            <Alert variant="destructive">
              <AlertTitle>The refund couldn&apos;t be made</AlertTitle>
              <AlertDescription>{refund.error.message}</AlertDescription>
            </Alert>
          ) : null}
          <Field data-invalid={(amount && !valid) || fieldError ? true : undefined}>
            <FieldLabel htmlFor="refund-amount">Amount (UGX)</FieldLabel>
            <Input
              id="refund-amount"
              inputMode="numeric"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
              aria-invalid={(amount && !valid) || fieldError ? true : undefined}
            />
            <FieldDescription>
              Up to <Amount value={remaining} /> not yet refunded. The network&apos;s transfer fee
              is taken from your balance.
            </FieldDescription>
            {amount && !valid ? (
              <FieldError>
                Enter a whole amount from 1 to {remaining.toLocaleString("en-GB")}.
              </FieldError>
            ) : fieldError ? (
              <FieldError>{fieldError}</FieldError>
            ) : null}
          </Field>
          <Field>
            <FieldLabel htmlFor="refund-reason">Reason (optional)</FieldLabel>
            <Input
              id="refund-reason"
              maxLength={200}
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              placeholder="Item returned"
            />
            <FieldDescription>For your records. The payer doesn&apos;t see it.</FieldDescription>
          </Field>
          <div className="flex flex-wrap gap-2">
            <Button type="submit" disabled={!valid || refund.isPending}>
              Review refund
            </Button>
            <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
              Cancel
            </Button>
          </div>
        </FieldGroup>
      </form>
      <AlertDialog open={confirm} onOpenChange={setConfirm}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              Refund UGX {valid ? parsed.toLocaleString("en-GB") : ""} to {payment.payer}?
            </AlertDialogTitle>
            <AlertDialogDescription>
              The money is sent back to the payer&apos;s mobile money account and can&apos;t be
              recalled. Large refunds wait for another owner or admin to approve.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel disabled={refund.isPending}>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={refund.isPending}
              onClick={() => refund.mutate()}
            >
              {refund.isPending ? <Spinner data-icon="inline-start" /> : null}
              Refund payment
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </section>
  );
}

/** Refunds waiting for a second owner or admin. Hidden when there are none. */
export function RefundApprovals({
  organizationId,
  canDecide,
}: {
  organizationId: string;
  canDecide: boolean;
}) {
  const queryClient = useQueryClient();
  const waiting = useQuery({
    queryKey: ["organizations", organizationId, "refunds", "awaiting_approval"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/refunds", {
          params: {
            path: { organization_id: organizationId },
            query: { status: "awaiting_approval" },
          },
        }),
      ),
  });
  const decide = useMutation({
    mutationFn: async (v: { refund: OrganizationRefund; decision: "approve" | "reject" }) =>
      unwrap(
        await browserApi.POST("/v1/organizations/{organization_id}/refunds/{refund_id}/decision", {
          params: { path: { organization_id: organizationId, refund_id: v.refund.id } },
          body: { decision: v.decision },
        }),
      ),
    onSuccess: (_, v) => {
      toast.success(v.decision === "approve" ? "Refund approved and sent" : "Refund rejected");
      void queryClient.invalidateQueries({ queryKey: ["organizations", organizationId] });
      void queryClient.invalidateQueries({ queryKey: ["projects"] });
    },
    onError: (e) => toast.error(e.message),
  });

  if (!waiting.data || waiting.data.length === 0) return null;
  return (
    <Card>
      <CardHeader>
        <CardTitle>Refunds waiting for approval</CardTitle>
        <CardDescription>
          Large refunds need a second owner or admin. The money is set aside until then.
        </CardDescription>
      </CardHeader>
      <CardContent>
        <ul className="divide-y divide-border">
          {waiting.data.map((r) => {
            const busy = decide.isPending && decide.variables?.refund.id === r.id;
            return (
              <li key={r.id} className="flex flex-wrap items-center justify-between gap-3 py-3">
                <div className="grid min-w-0 gap-0.5">
                  <Amount value={r.amount.amount_minor} />
                  <span className="text-caption text-muted-foreground">
                    {r.payment_description} · <span className="font-mono">{r.payer}</span> ·{" "}
                    {r.requested_by_name
                      ? `asked by ${r.requested_by_name}`
                      : "asked with an API key"}{" "}
                    · {formatDateTime(r.created_at)}
                  </span>
                  {r.reason ? <span className="text-ui">{r.reason}</span> : null}
                </div>
                {canDecide ? (
                  <div className="flex flex-wrap items-center gap-2">
                    {r.requested_by_you ? (
                      <span className="text-caption text-muted-foreground">
                        Another owner or admin must approve
                      </span>
                    ) : (
                      <Button
                        size="sm"
                        disabled={busy}
                        onClick={() => decide.mutate({ refund: r, decision: "approve" })}
                      >
                        {busy && decide.variables?.decision === "approve" ? (
                          <Spinner data-icon="inline-start" />
                        ) : null}
                        Approve refund
                      </Button>
                    )}
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={busy}
                      onClick={() => decide.mutate({ refund: r, decision: "reject" })}
                    >
                      {r.requested_by_you ? "Cancel refund" : "Reject"}
                    </Button>
                  </div>
                ) : null}
              </li>
            );
          })}
        </ul>
      </CardContent>
    </Card>
  );
}
