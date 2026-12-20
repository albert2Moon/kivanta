"use client";

import { useState } from "react";
import { toast } from "sonner";

import { OptionSelect } from "@/components/kivanta/option-select";
import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import {
  useBranches,
  useBusinessPayment,
  useRequestPayment,
} from "@/features/business-payments/queries";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { badgeStatus } from "@/features/payments/transactions-view";

const outcomeText: Record<string, string> = {
  created: "Sending the request to the customer's phone…",
  pending: "Waiting for the customer to approve on their phone.",
  succeeded: "Paid. The provider has confirmed the payment.",
  failed: "The payment failed.",
  expired: "The customer didn't approve in time.",
  cancelled: "The payment was cancelled.",
};

export function RequestPaymentView() {
  const { organization } = useActiveMembership();
  const canCreate = useCan("payments.create");
  const verified = organization.verification_status === "verified";
  const branches = useBranches(organization.id);
  const request = useRequestPayment(organization.id);
  const [form, setForm] = useState({ amount: "", phone: "", description: "", branch: "none" });
  // One key per submission attempt: a double click or retry can't charge twice.
  const [key, setKey] = useState(() => crypto.randomUUID());
  const [error, setError] = useState<string | null>(null);
  const [paymentId, setPaymentId] = useState<string | null>(null);
  const payment = useBusinessPayment(organization.id, paymentId, true).data?.payment;
  const activeBranches = branches.data?.filter((b) => b.status === "active") ?? [];

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    const amount = Number(form.amount.replace(/[,\s]/g, ""));
    if (!Number.isInteger(amount) || amount < 1) return setError("Enter the amount in shillings.");
    if (!form.description.trim()) return setError("Say what the payment is for.");
    try {
      const created = await request.mutateAsync({
        key,
        body: {
          amount_minor: amount,
          phone: form.phone,
          description: form.description.trim(),
          branch_id: form.branch === "none" ? undefined : form.branch,
        },
      });
      setPaymentId(created.id);
      toast.success("Request sent to the customer's phone");
    } catch (err) {
      setError(err instanceof Error ? err.message : "The request couldn't be sent.");
    }
  };

  const reset = () => {
    setForm({ amount: "", phone: "", description: "", branch: form.branch });
    setKey(crypto.randomUUID());
    setPaymentId(null);
    setError(null);
  };

  return (
    <div className="grid max-w-3xl gap-6">
      <PageHeader
        title="Request a payment"
        label={verified ? undefined : <TestDataLabel />}
        description="The customer gets a prompt on their phone and approves it with their mobile money PIN."
      />
      {verified ? null : (
        <Alert>
          <AlertTitle>Test mode</AlertTitle>
          <AlertDescription>
            Until your business is verified, requests go to the network sandboxes and no real money
            moves.
          </AlertDescription>
        </Alert>
      )}
      {paymentId && payment ? (
        <Card>
          <CardHeader>
            <CardTitle>{payment.description}</CardTitle>
            <CardDescription>{outcomeText[payment.status]}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-4">
            <div className="flex items-center justify-between">
              <Amount value={payment.amount.amount_minor} size="heading" />
              <TransactionStatusBadge status={badgeStatus(payment.status)} />
            </div>
            <p className="text-caption text-muted-foreground">
              Payer {payment.payer}
              {payment.failure_reason ? ` · ${payment.failure_reason.replace(/_/g, " ")}` : ""}
            </p>
            <div>
              <Button variant="outline" onClick={reset}>
                Request another payment
              </Button>
            </div>
          </CardContent>
        </Card>
      ) : (
        <Card>
          <CardContent>
            <form onSubmit={submit} noValidate>
              <FieldGroup>
                {error ? (
                  <Alert variant="destructive">
                    <AlertDescription>{error}</AlertDescription>
                  </Alert>
                ) : null}
                <Field>
                  <FieldLabel htmlFor="amount">Amount (UGX)</FieldLabel>
                  <Input
                    id="amount"
                    inputMode="numeric"
                    value={form.amount}
                    onChange={(e) => setForm({ ...form, amount: e.target.value })}
                    placeholder="5,000"
                  />
                </Field>
                <Field>
                  <FieldLabel htmlFor="phone">Customer&apos;s phone number</FieldLabel>
                  <Input
                    id="phone"
                    type="tel"
                    value={form.phone}
                    onChange={(e) => setForm({ ...form, phone: e.target.value })}
                    placeholder="0772 123 456"
                  />
                  <FieldDescription>An MTN Mobile Money or Airtel Money number.</FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="description">What is it for?</FieldLabel>
                  <Input
                    id="description"
                    maxLength={160}
                    value={form.description}
                    onChange={(e) => setForm({ ...form, description: e.target.value })}
                    placeholder="2 bags of cement"
                  />
                  <FieldDescription>The customer may see this on their phone.</FieldDescription>
                </Field>
                {activeBranches.length > 0 ? (
                  <Field>
                    <FieldLabel htmlFor="branch">Branch</FieldLabel>
                    <OptionSelect
                      id="branch"
                      value={form.branch}
                      onValueChange={(branch) => setForm({ ...form, branch })}
                      options={[
                        { value: "none", label: "No branch" },
                        ...activeBranches.map((b) => ({ value: b.id, label: b.name })),
                      ]}
                    />
                  </Field>
                ) : null}
                <div>
                  <Button type="submit" disabled={!canCreate || request.isPending}>
                    {request.isPending ? <Spinner data-icon="inline-start" /> : null}
                    Send request
                  </Button>
                </div>
              </FieldGroup>
            </form>
          </CardContent>
        </Card>
      )}
    </div>
  );
}
