"use client";

import type { Invoice } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { BellRing, Copy, FileText, Plus, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { PageHeader } from "@/components/kivanta/page-header";
import { StateLabel, StatusText } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Amount } from "@/components/kivanta/transaction-status-badge";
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
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { QrCode } from "@/features/business-payments/qr-code";
import {
  invoiceNumber,
  linkUrl,
  useInvoiceMutations,
  useInvoiceReminders,
  useInvoices,
  useSendInvoiceReminder,
} from "@/features/business-payments/queries";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { formatDate, formatDateTime } from "@/lib/format";

export function InvoicesView() {
  const { organization } = useActiveMembership();
  const verified = organization.verification_status === "verified";
  const canCreate = useCan("payments.create");
  const invoices = useInvoices(organization.id);
  const [createOpen, setCreateOpen] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);
  const open = invoices.data?.find((i) => i.id === openId) ?? null;

  const columns = useMemo<ColumnDef<Invoice, unknown>[]>(
    () => [
      {
        accessorKey: "number",
        header: "Invoice",
        cell: ({ row }) => (
          <Button
            variant="link"
            className="h-auto p-0 font-mono text-code"
            onClick={() => setOpenId(row.original.id)}
          >
            {invoiceNumber(row.original.number)}
          </Button>
        ),
      },
      { accessorKey: "customer_name", header: "Customer" },
      {
        accessorKey: "due_date",
        header: "Due",
        cell: ({ row }) => (
          <span className="text-muted-foreground">
            {row.original.due_date ? formatDate(row.original.due_date) : "—"}
          </span>
        ),
      },
      {
        accessorKey: "total_minor",
        header: "Total",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.total_minor} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) =>
          row.original.late_payment_state ? (
            <StatusText tone={row.original.late_payment_state === "awaiting" ? "blocked" : "off"}>
              Paid after voiding
            </StatusText>
          ) : (
            <StateLabel state={row.original.status} />
          ),
      },
    ],
    [],
  );

  const createButton = canCreate ? (
    <Button onClick={() => setCreateOpen(true)}>
      <Plus data-icon="inline-start" /> New invoice
    </Button>
  ) : null;

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Invoices"
        label={verified ? undefined : <TestDataLabel />}
        description="Itemised bills with their own payment link. An invoice is marked paid once the provider confirms the payment."
        actions={invoices.data && invoices.data.length > 0 ? createButton : null}
      />
      {invoices.isPending ? (
        <Skeleton className="h-32" />
      ) : invoices.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{invoices.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={invoices.data}
          density="comfortable"
          filterPlaceholder={invoices.data.length > 10 ? "Search invoices" : undefined}
          empty={
            <Empty className="border border-border">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <FileText />
                </EmptyMedia>
                <EmptyTitle>No invoices</EmptyTitle>
                <EmptyDescription>
                  Bill a customer and send them a link to pay with mobile money.
                </EmptyDescription>
              </EmptyHeader>
              {createButton ? <EmptyContent>{createButton}</EmptyContent> : null}
            </Empty>
          }
        />
      )}
      <CreateInvoiceDialog
        open={createOpen}
        onOpenChange={setCreateOpen}
        onCreated={(invoice) => {
          setCreateOpen(false);
          setOpenId(invoice.id);
        }}
      />
      <InvoiceSheet invoice={open} canManage={canCreate} onClose={() => setOpenId(null)} />
    </div>
  );
}

function InvoiceSheet({
  invoice,
  canManage,
  onClose,
}: {
  invoice: Invoice | null;
  canManage: boolean;
  onClose: () => void;
}) {
  const { organization } = useActiveMembership();
  const { void: voidInvoice } = useInvoiceMutations(organization.id);
  const [confirm, setConfirm] = useState(false);
  if (!invoice) return null;
  const url = linkUrl(invoice.link_slug);
  const message = `${organization.name}: invoice ${invoiceNumber(invoice.number)} for UGX ${invoice.total_minor.toLocaleString("en-UG")}. Pay here: ${url}`;
  return (
    <Sheet open onOpenChange={(o) => !o && onClose()}>
      <SheetContent className="overflow-y-auto">
        <SheetHeader>
          <SheetTitle>{invoiceNumber(invoice.number)}</SheetTitle>
          <SheetDescription>{invoice.customer_name}</SheetDescription>
        </SheetHeader>
        <div className="grid gap-6 px-4 pb-6">
          <div className="flex items-center justify-between">
            <Amount value={invoice.total_minor} size="heading" />
            <StateLabel state={invoice.status} />
          </div>
          <table className="w-full text-ui">
            <thead>
              <tr className="text-caption text-muted-foreground">
                <th className="py-1 text-left font-normal">Item</th>
                <th className="py-1 text-right font-normal">Qty</th>
                <th className="py-1 text-right font-normal">Amount</th>
              </tr>
            </thead>
            <tbody>
              {invoice.items.map((item, i) => (
                <tr key={i} className="border-t border-border">
                  <td className="py-2">{item.description}</td>
                  <td className="amount py-2 text-right">{item.quantity}</td>
                  <td className="py-2 text-right">
                    <Amount value={item.quantity * item.unit_amount_minor} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {invoice.status === "open" ? (
            <section className="grid justify-items-center gap-3">
              <QrCode value={url} label={`QR code to pay ${invoiceNumber(invoice.number)}`} />
              <div className="flex flex-wrap justify-center gap-2">
                <Button
                  variant="outline"
                  onClick={async () => {
                    await navigator.clipboard.writeText(url);
                    toast.success("Link copied");
                  }}
                >
                  <Copy data-icon="inline-start" /> Copy link
                </Button>
                <Button
                  variant="outline"
                  render={
                    <a
                      href={`https://wa.me/?text=${encodeURIComponent(message)}`}
                      target="_blank"
                      rel="noreferrer"
                    />
                  }
                  nativeButton={false}
                >
                  Share on WhatsApp
                </Button>
              </div>
            </section>
          ) : invoice.paid_at ? (
            <p className="text-ui text-muted-foreground">Paid {formatDate(invoice.paid_at)}.</p>
          ) : null}
          {invoice.note ? <p className="text-ui text-muted-foreground">{invoice.note}</p> : null}
          <LatePayment invoice={invoice} />
          <Reminders invoice={invoice} />
          {canManage && invoice.status === "open" ? (
            <div>
              <Button variant="ghost" className="text-destructive" onClick={() => setConfirm(true)}>
                <Trash2 data-icon="inline-start" /> Void invoice
              </Button>
            </div>
          ) : null}
        </div>
        <AlertDialog open={confirm} onOpenChange={setConfirm}>
          <AlertDialogContent>
            <AlertDialogHeader>
              <AlertDialogTitle>Void {invoiceNumber(invoice.number)}?</AlertDialogTitle>
              <AlertDialogDescription>
                Its payment link stops working. This can&apos;t be undone.
              </AlertDialogDescription>
            </AlertDialogHeader>
            <AlertDialogFooter>
              <AlertDialogCancel>Cancel</AlertDialogCancel>
              <AlertDialogAction
                variant="destructive"
                onClick={async () => {
                  try {
                    await voidInvoice.mutateAsync(invoice.id);
                    toast.success("Invoice voided");
                  } catch (err) {
                    toast.error(err instanceof Error ? err.message : "Couldn't void the invoice.");
                  }
                  setConfirm(false);
                }}
              >
                Void invoice
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      </SheetContent>
    </Sheet>
  );
}

const lateState: Record<string, string> = {
  kept: "Kept as a normal payment. You can still refund all or part of it from Transactions.",
  refunding: "Refund on its way to the payer.",
  refunded: "Refunded to the payer in full.",
  refund_failed:
    "The network couldn't send the refund. The money is back in your available balance; you can try again or keep it.",
};

/** A payment that arrived after the invoice was voided: keep it or refund it. */
function LatePayment({ invoice }: { invoice: Invoice }) {
  const { organization } = useActiveMembership();
  const canDecide = useCan("payouts.manage");
  const { latePayment } = useInvoiceMutations(organization.id);
  const [refund, setRefund] = useState(false);
  const state = invoice.late_payment_state;
  if (!state) return null;
  const open = state === "awaiting" || state === "refund_failed";
  const decide = async (decision: "keep" | "refund") => {
    try {
      await latePayment.mutateAsync({ invoiceId: invoice.id, decision });
      toast.success(decision === "keep" ? "Payment kept" : "Refund started");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Couldn't save your decision.");
    }
    setRefund(false);
  };
  return (
    <Alert>
      <AlertTitle>Paid after voiding</AlertTitle>
      <AlertDescription className="grid gap-3">
        <p>
          {state === "awaiting"
            ? "The customer paid while this invoice was being voided. Keep the payment, or refund it to the number that paid."
            : lateState[state]}
        </p>
        {open && canDecide ? (
          <div className="flex flex-wrap gap-2">
            <Button
              variant="outline"
              disabled={latePayment.isPending}
              onClick={() => decide("keep")}
            >
              Keep payment
            </Button>
            <Button
              variant="outline"
              disabled={latePayment.isPending}
              onClick={() => setRefund(true)}
            >
              Refund payer
            </Button>
          </div>
        ) : null}
      </AlertDescription>
      <AlertDialog open={refund} onOpenChange={setRefund}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Refund {invoiceNumber(invoice.number)}?</AlertDialogTitle>
            <AlertDialogDescription>
              The payer gets the full amount back. It comes out of your held or available balance,
              Kivanta returns its fee, and the network&apos;s transfer fee is taken from your
              available balance.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction disabled={latePayment.isPending} onClick={() => decide("refund")}>
              Refund payer
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </Alert>
  );
}

const reminderLabel: Record<string, string> = {
  before_due: "3 days before the due date",
  due_today: "On the due date",
  overdue: "3 days after the due date",
  manual: "Sent by your team",
};

/** Reminders to the customer: history, and sending one now. */
function Reminders({ invoice }: { invoice: Invoice }) {
  const { organization } = useActiveMembership();
  const canSend = useCan("notifications.manage");
  const reminders = useInvoiceReminders(organization.id, invoice.id);
  const send = useSendInvoiceReminder(organization.id, invoice.id);
  const contact = invoice.customer_phone ?? invoice.customer_email;
  const rows = reminders.data ?? [];
  if (invoice.status !== "open" && rows.length === 0) return null;
  return (
    <section className="grid gap-3">
      <div className="flex items-center justify-between gap-4">
        <h3 className="text-ui font-medium">Reminders</h3>
        {canSend && invoice.status === "open" && contact ? (
          <Button
            variant="outline"
            disabled={send.isPending}
            onClick={async () => {
              try {
                await send.mutateAsync();
                toast.success(`Reminder sent to ${contact}`);
              } catch (err) {
                toast.error(err instanceof Error ? err.message : "Couldn't send the reminder.");
              }
            }}
          >
            {send.isPending ? (
              <Spinner data-icon="inline-start" />
            ) : (
              <BellRing data-icon="inline-start" />
            )}
            Send reminder
          </Button>
        ) : null}
      </div>
      {invoice.status === "open" && !contact ? (
        <p className="text-caption text-muted-foreground">
          This invoice has no customer phone number or email, so no reminders can be sent.
        </p>
      ) : (
        <p className="text-caption text-muted-foreground">
          By SMS to the customer&apos;s phone (or email when there is no phone). Each reminder uses
          credits.
        </p>
      )}
      {reminders.isPending ? (
        <Skeleton className="h-10" />
      ) : rows.length === 0 ? (
        <p className="text-ui text-muted-foreground">No reminders yet.</p>
      ) : (
        <ul className="grid gap-2">
          {rows.map((r) => (
            <li key={r.id} className="grid gap-0.5">
              <StatusText tone={r.message_id ? "on" : "blocked"}>
                {reminderLabel[r.kind] ?? r.kind}
                {r.channel ? ` · ${r.channel === "sms" ? "SMS" : "Email"}` : ""}
              </StatusText>
              <span className="pl-[15px] text-caption text-muted-foreground">
                {formatDateTime(r.created_at)}
                {r.skipped_reason ? ` · Not sent: ${r.skipped_reason}` : ""}
              </span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

type ItemDraft = { description: string; quantity: string; amount: string };
const emptyItem: ItemDraft = { description: "", quantity: "1", amount: "" };
const toNumber = (v: string) => Number(v.replace(/[,\s]/g, ""));

function CreateInvoiceDialog({
  open,
  onOpenChange,
  onCreated,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onCreated: (invoice: Invoice) => void;
}) {
  const { organization } = useActiveMembership();
  const { create } = useInvoiceMutations(organization.id);
  const [customer, setCustomer] = useState({ name: "", phone: "", email: "", due: "", note: "" });
  const [items, setItems] = useState<ItemDraft[]>([emptyItem]);
  const [error, setError] = useState<string | null>(null);
  const total = items.reduce(
    (sum, i) => sum + (toNumber(i.quantity) || 0) * (toNumber(i.amount) || 0),
    0,
  );

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (customer.name.trim().length < 2) return setError("Enter the customer's name.");
    const parsed = items.map((i) => ({
      description: i.description.trim(),
      quantity: toNumber(i.quantity),
      unit_amount_minor: toNumber(i.amount),
    }));
    if (
      parsed.some(
        (i) =>
          !i.description ||
          !Number.isInteger(i.quantity) ||
          i.quantity < 1 ||
          !Number.isInteger(i.unit_amount_minor) ||
          i.unit_amount_minor < 1,
      )
    )
      return setError("Each item needs a description, a quantity and a price in shillings.");
    try {
      const invoice = await create.mutateAsync({
        customer_name: customer.name.trim(),
        customer_phone: customer.phone.trim() || undefined,
        customer_email: customer.email.trim() || undefined,
        due_date: customer.due || undefined,
        note: customer.note.trim() || undefined,
        items: parsed,
      });
      setCustomer({ name: "", phone: "", email: "", due: "", note: "" });
      setItems([emptyItem]);
      onCreated(invoice);
      toast.success(`${invoiceNumber(invoice.number)} created`);
    } catch (err) {
      setError(err instanceof Error ? err.message : "The invoice couldn't be created.");
    }
  };

  const setItem = (index: number, patch: Partial<ItemDraft>) =>
    setItems(items.map((it, i) => (i === index ? { ...it, ...patch } : it)));

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>New invoice</DialogTitle>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <div className="grid gap-4 sm:grid-cols-2">
              <Field>
                <FieldLabel htmlFor="inv-name">Customer name</FieldLabel>
                <Input
                  id="inv-name"
                  value={customer.name}
                  onChange={(e) => setCustomer({ ...customer, name: e.target.value })}
                  autoFocus
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="inv-phone">Customer phone</FieldLabel>
                <Input
                  id="inv-phone"
                  type="tel"
                  value={customer.phone}
                  onChange={(e) => setCustomer({ ...customer, phone: e.target.value })}
                  placeholder="Optional"
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="inv-email">Customer email</FieldLabel>
                <Input
                  id="inv-email"
                  type="email"
                  value={customer.email}
                  onChange={(e) => setCustomer({ ...customer, email: e.target.value })}
                  placeholder="Optional"
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="inv-due">Due date</FieldLabel>
                <Input
                  id="inv-due"
                  type="date"
                  value={customer.due}
                  onChange={(e) => setCustomer({ ...customer, due: e.target.value })}
                />
              </Field>
            </div>
            <fieldset className="grid gap-2">
              <legend className="mb-2 text-ui font-medium">Items</legend>
              {items.map((item, i) => (
                <div key={i} className="grid grid-cols-[1fr_5rem_8rem_auto] items-end gap-2">
                  <Input
                    aria-label={`Item ${i + 1} description`}
                    placeholder="Description"
                    value={item.description}
                    onChange={(e) => setItem(i, { description: e.target.value })}
                  />
                  <Input
                    aria-label={`Item ${i + 1} quantity`}
                    inputMode="numeric"
                    value={item.quantity}
                    onChange={(e) => setItem(i, { quantity: e.target.value })}
                  />
                  <Input
                    aria-label={`Item ${i + 1} price (UGX)`}
                    inputMode="numeric"
                    placeholder="Price"
                    value={item.amount}
                    onChange={(e) => setItem(i, { amount: e.target.value })}
                  />
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    aria-label={`Remove item ${i + 1}`}
                    disabled={items.length === 1}
                    onClick={() => setItems(items.filter((_, j) => j !== i))}
                  >
                    <Trash2 />
                  </Button>
                </div>
              ))}
              <div className="flex items-center justify-between">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={items.length >= 50}
                  onClick={() => setItems([...items, emptyItem])}
                >
                  <Plus data-icon="inline-start" /> Add item
                </Button>
                <span className="text-ui">
                  Total <Amount value={total} />
                </span>
              </div>
            </fieldset>
            <Field>
              <FieldLabel htmlFor="inv-note">Note</FieldLabel>
              <Input
                id="inv-note"
                maxLength={500}
                value={customer.note}
                onChange={(e) => setCustomer({ ...customer, note: e.target.value })}
              />
              <FieldDescription>Optional. Shown to the customer.</FieldDescription>
            </Field>
          </FieldGroup>
          <DialogFooter className="mt-6">
            <Button variant="outline" type="button" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={create.isPending}>
              {create.isPending ? <Spinner data-icon="inline-start" /> : null}
              Create invoice
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
