"use client";

import { type PublicLink, unwrap } from "@kivanta/api-client";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { badgeStatus } from "@/features/payments/transactions-view";
import { browserApi } from "@/lib/api/browser";
import { formatDate } from "@/lib/format";

const message: Record<string, string> = {
  created: "Sending the request to your phone…",
  pending: "Check your phone and enter your mobile money PIN to approve.",
  succeeded: "Payment received. Thank you!",
  failed: "The payment didn't go through. You can try again.",
  expired: "The request timed out before it was approved. You can try again.",
  cancelled: "The payment was cancelled.",
};

export function Checkout({ slug, link }: { slug: string; link: PublicLink }) {
  const [phone, setPhone] = useState("");
  const [amount, setAmount] = useState("");
  const [key, setKey] = useState(() => crypto.randomUUID());
  const [paymentId, setPaymentId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [sending, setSending] = useState(false);

  const status = useQuery({
    queryKey: ["checkout", slug, paymentId],
    enabled: Boolean(paymentId),
    refetchInterval: (q) =>
      ["created", "pending"].includes(q.state.data?.status ?? "pending") ? 3000 : false,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/public/payment-links/{slug}/payments/{payment_id}", {
          params: { path: { slug, payment_id: paymentId! } },
        }),
      ),
  });

  const pay = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    const entered = Number(amount.replace(/[,\s]/g, ""));
    if (link.amount_minor == null && (!Number.isInteger(entered) || entered < 1))
      return setError("Enter the amount in shillings.");
    setSending(true);
    try {
      const payment = unwrap(
        await browserApi.POST("/v1/public/payment-links/{slug}/payments", {
          params: { path: { slug } },
          body: {
            phone,
            amount_minor: link.amount_minor == null ? entered : undefined,
            idempotency_key: key,
          },
        }),
      );
      setPaymentId(payment.id);
    } catch (err) {
      setError(err instanceof Error ? err.message : "The payment couldn't be started.");
    } finally {
      setSending(false);
    }
  };

  const retry = () => {
    setKey(crypto.randomUUID());
    setPaymentId(null);
  };

  const current = status.data;
  const done = current && !["created", "pending"].includes(current.status);

  return (
    <Card>
      <CardHeader>
        <CardDescription>
          {link.business_name}
          {link.branch_name ? ` · ${link.branch_name}` : ""}
        </CardDescription>
        <CardTitle className="flex items-center gap-2">
          {link.title} {link.test_mode ? <TestDataLabel /> : null}
        </CardTitle>
        {link.description && !link.invoice ? (
          <CardDescription>{link.description}</CardDescription>
        ) : null}
      </CardHeader>
      <CardContent className="grid gap-6">
        {link.invoice ? (
          <table className="w-full text-ui">
            <caption className="mb-2 text-left text-caption text-muted-foreground">
              For {link.invoice.customer_name}
              {link.invoice.due_date ? ` · due ${formatDate(link.invoice.due_date)}` : ""}
            </caption>
            <tbody>
              {link.invoice.items.map((item, i) => (
                <tr key={i} className="border-t border-border">
                  <td className="py-2">
                    {item.description}
                    {item.quantity > 1 ? ` × ${item.quantity}` : ""}
                  </td>
                  <td className="py-2 text-right">
                    <Amount value={item.quantity * item.unit_amount_minor} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : null}
        {link.amount_minor != null ? (
          <Amount value={link.amount_minor} currency={link.currency} size="display" />
        ) : null}
        {link.test_mode ? (
          <Alert>
            <AlertDescription>
              Test mode: this business isn&apos;t verified yet, so no real money moves.
            </AlertDescription>
          </Alert>
        ) : null}
        {paymentId ? (
          <div className="grid gap-4" aria-live="polite">
            {current ? (
              <>
                <TransactionStatusBadge status={badgeStatus(current.status)} />
                <p className="text-ui">{current.failure_message ?? message[current.status]}</p>
              </>
            ) : (
              <Spinner />
            )}
            {done && current?.status !== "succeeded" ? (
              <Button variant="outline" onClick={retry}>
                Try again
              </Button>
            ) : null}
          </div>
        ) : (
          <form onSubmit={pay} noValidate>
            <FieldGroup>
              {error ? (
                <Alert variant="destructive">
                  <AlertDescription>{error}</AlertDescription>
                </Alert>
              ) : null}
              {link.amount_minor == null ? (
                <Field>
                  <FieldLabel htmlFor="amount">Amount (UGX)</FieldLabel>
                  <Input
                    id="amount"
                    inputMode="numeric"
                    value={amount}
                    onChange={(e) => setAmount(e.target.value)}
                    placeholder="5,000"
                  />
                </Field>
              ) : null}
              <Field>
                <FieldLabel htmlFor="phone">
                  Your MTN Mobile Money or Airtel Money number
                </FieldLabel>
                <Input
                  id="phone"
                  type="tel"
                  autoComplete="tel"
                  value={phone}
                  onChange={(e) => setPhone(e.target.value)}
                  placeholder="0772 123 456"
                />
                <FieldDescription>
                  You&apos;ll get a prompt on this phone to approve.
                </FieldDescription>
              </Field>
              <Button type="submit" size="lg" disabled={sending}>
                {sending ? <Spinner data-icon="inline-start" /> : null}
                Pay
              </Button>
            </FieldGroup>
          </form>
        )}
      </CardContent>
    </Card>
  );
}
