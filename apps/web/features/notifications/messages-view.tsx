"use client";

import type { Message, MessageDetail } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { MessageSquare, Send } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { OptionSelect } from "@/components/kivanta/option-select";
import { PageHeader } from "@/components/kivanta/page-header";
import { StatusText, type StatusTone } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Alert, AlertDescription } from "@/components/ui/alert";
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
import { Textarea } from "@/components/ui/textarea";
import {
  useCredits,
  useMessage,
  useMessageTemplates,
  useMessages,
  useNotificationSettings,
  useSendMessage,
  useUpdateNotificationSettings,
} from "@/features/notifications/queries";
import { MessagePreviewPanel } from "@/features/notifications/message-preview";
import { TemplatesCard } from "@/features/notifications/templates-card";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { formatDateTime } from "@/lib/format";

/** The message's current state in words (design system: submitted → accepted → delivered). */
const statusLabel: Record<string, string> = {
  queued: "Submitted",
  sent: "Accepted",
  delivered: "Delivered",
  failed: "Failed",
};
const statusTone = (status: string): StatusTone =>
  status === "failed" ? "blocked" : status === "delivered" ? "on" : "off";

const sourceLabel: Record<string, string> = {
  api: "API",
  dashboard: "Dashboard",
  receipt: "Payment receipt",
};

/** gsm-7 segments, as the API counts them (estimate for the form). */
function segments(body: string): number {
  if (!body) return 0;
  const gsm = [...body].every((c) => c === "\n" || (c >= " " && c <= "~"));
  const len = [...body].length;
  const [single, multi] = gsm ? [160, 153] : [70, 67];
  return len <= single ? 1 : Math.ceil(len / multi);
}

export function MessagesView({
  title,
  description,
  creditsHref,
  billingHref,
  showReceipts,
}: {
  title: string;
  description: string;
  creditsHref: Route;
  billingHref: Route;
  showReceipts: boolean;
}) {
  const { organization } = useActiveMembership();
  const test = organization.verification_status !== "verified";
  const canSend = useCan("notifications.manage");
  const messages = useMessages(organization.id);
  const [sending, setSending] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);

  const columns = useMemo<ColumnDef<Message, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Date",
        cell: ({ row }) => (
          <Button variant="link" className="h-auto p-0" onClick={() => setOpenId(row.original.id)}>
            {formatDateTime(row.original.created_at)}
          </Button>
        ),
      },
      {
        accessorKey: "channel",
        header: "Channel",
        cell: ({ row }) => (row.original.channel === "sms" ? "SMS" : "Email"),
      },
      {
        accessorKey: "recipient",
        header: "To",
        cell: ({ row }) => <span className="font-mono text-code">{row.original.recipient}</span>,
      },
      {
        accessorKey: "source",
        header: "From",
        cell: ({ row }) => sourceLabel[row.original.source] ?? row.original.source,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => (
          <StatusText tone={statusTone(row.original.status)}>
            {statusLabel[row.original.status]}
          </StatusText>
        ),
      },
    ],
    [],
  );

  const sendButton = canSend ? (
    <Button onClick={() => setSending(true)}>
      <Send data-icon="inline-start" /> Send a message
    </Button>
  ) : null;

  return (
    <div className="grid gap-6">
      <PageHeader
        title={title}
        label={test ? <TestDataLabel /> : undefined}
        description={description}
        actions={messages.rows.length > 0 ? sendButton : null}
      />
      {showReceipts ? <ReceiptSettings creditsHref={creditsHref} /> : null}
      {showReceipts ? <ReminderSettings /> : null}
      <TemplatesCard billingHref={billingHref} />
      {messages.isPending ? (
        <Skeleton className="h-32" />
      ) : messages.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{messages.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={messages.rows}
          server={messages.paging}
          empty={
            <Empty className="border border-border">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <MessageSquare />
                </EmptyMedia>
                <EmptyTitle>No messages yet</EmptyTitle>
                <EmptyDescription>
                  Messages use SMS or email credits.{" "}
                  <Link className="underline" href={creditsHref}>
                    Buy a bundle
                  </Link>{" "}
                  to get started.
                </EmptyDescription>
              </EmptyHeader>
              {sendButton ? <EmptyContent>{sendButton}</EmptyContent> : null}
            </Empty>
          }
        />
      )}
      {sending ? <SendDialog creditsHref={creditsHref} onClose={() => setSending(false)} /> : null}
      {openId ? <MessageSheet id={openId} onClose={() => setOpenId(null)} /> : null}
    </div>
  );
}

function ReceiptSettings({ creditsHref }: { creditsHref: Route }) {
  const { organization } = useActiveMembership();
  const canManage = useCan("notifications.manage");
  const settings = useNotificationSettings(organization.id);
  const update = useUpdateNotificationSettings(organization.id);
  const on = settings.data?.sms_receipts ?? false;
  return (
    <Card>
      <CardHeader>
        <CardTitle>Payment receipts by SMS</CardTitle>
        <CardDescription>
          When a payment from the dashboard, a payment link or a QR code succeeds, the payer gets an
          SMS receipt with the amount and the provider&apos;s reference. Each receipt uses one SMS
          credit; with no credits left, no receipt is sent.{" "}
          <Link className="underline" href={creditsHref}>
            SMS credits
          </Link>
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        <div className="flex items-center justify-between gap-4">
          {settings.isPending ? (
            <Skeleton className="h-6 w-24" />
          ) : (
            <StatusText tone={on ? "on" : "off"}>{on ? "On" : "Off"}</StatusText>
          )}
          <Button
            variant="outline"
            disabled={!canManage || settings.isPending || update.isPending}
            onClick={async () => {
              try {
                await update.mutateAsync({ ...settings.data!, sms_receipts: !on });
                toast.success(on ? "Receipts turned off" : "Receipts turned on");
              } catch (err) {
                toast.error(err instanceof Error ? err.message : "Couldn't save the setting.");
              }
            }}
          >
            {update.isPending ? <Spinner data-icon="inline-start" /> : null}
            {on ? "Turn off" : "Turn on"}
          </Button>
        </div>
        <MessagePreviewPanel
          scope={{ organizationId: organization.id }}
          request={{ automatic: "payment_receipt" }}
          note="Shown for a UGX 25,000 payment; the real amount and reference are used."
        />
      </CardContent>
    </Card>
  );
}

const NO_TEMPLATE = "none";

/** Automatic reminders to customers about open invoices (business only). */
function ReminderSettings() {
  const { organization } = useActiveMembership();
  const canManage = useCan("notifications.manage");
  const settings = useNotificationSettings(organization.id);
  const templates = useMessageTemplates(organization.id).data?.templates ?? [];
  const update = useUpdateNotificationSettings(organization.id);
  const on = settings.data?.invoice_reminders ?? false;
  const templateId = settings.data?.invoice_reminder_template_id ?? NO_TEMPLATE;
  const save = async (
    change: { invoice_reminders?: boolean; invoice_reminder_template_id?: string | null },
    done: string,
  ) => {
    if (!settings.data) return;
    try {
      await update.mutateAsync({ ...settings.data, ...change });
      toast.success(done);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Couldn't save the setting.");
    }
  };
  return (
    <Card>
      <CardHeader>
        <CardTitle>Invoice reminders</CardTitle>
        <CardDescription>
          Remind customers about open invoices 3 days before the due date, on the due date and 3
          days after, from 9:00 in the morning. Reminders go by SMS when the invoice has a phone
          number, otherwise by email, and use your credits. You can also send one from any open
          invoice.
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        <div className="flex items-center justify-between gap-4">
          {settings.isPending ? (
            <Skeleton className="h-6 w-24" />
          ) : (
            <StatusText tone={on ? "on" : "off"}>{on ? "On" : "Off"}</StatusText>
          )}
          <Button
            variant="outline"
            disabled={!canManage || settings.isPending || update.isPending}
            onClick={() =>
              save({ invoice_reminders: !on }, on ? "Reminders turned off" : "Reminders turned on")
            }
          >
            {update.isPending ? <Spinner data-icon="inline-start" /> : null}
            {on ? "Turn off" : "Turn on"}
          </Button>
        </div>
        <Field>
          <FieldLabel htmlFor="reminder-template">Wording</FieldLabel>
          <OptionSelect
            id="reminder-template"
            value={templateId}
            disabled={!canManage || settings.isPending || update.isPending}
            onValueChange={(id) =>
              save(
                { invoice_reminder_template_id: id === NO_TEMPLATE ? null : id },
                "Reminder wording saved",
              )
            }
            options={[
              { value: NO_TEMPLATE, label: "Kivanta's standard wording" },
              ...templates.map((t) => ({
                value: t.id,
                label: `${t.name} (${t.channel === "sms" ? "SMS" : "Email"}${t.kivanta_default ? ", Kivanta" : ""})`,
              })),
            ]}
          />
          <FieldDescription>
            A template can use {"{{customer_name}}"}, {"{{invoice_number}}"}, {"{{amount}}"},{" "}
            {"{{due_date}}"}, {"{{pay_link}}"} and {"{{business}}"}. It is used when its channel
            matches the customer&apos;s contact; otherwise the standard wording is sent.
          </FieldDescription>
        </Field>
        <MessagePreviewPanel
          scope={{ organizationId: organization.id }}
          request={{
            automatic: "invoice_reminder",
            channel: templates.find((t) => t.id === templateId)?.channel ?? "sms",
          }}
          note="Shown for an example invoice; each reminder uses the real invoice's details."
        />
      </CardContent>
    </Card>
  );
}

function SendDialog({ creditsHref, onClose }: { creditsHref: Route; onClose: () => void }) {
  const { organization } = useActiveMembership();
  const credits = useCredits(organization.id).data?.balances;
  const send = useSendMessage(organization.id);
  const templates = useMessageTemplates(organization.id).data?.templates ?? [];
  const [form, setForm] = useState({ channel: "sms", to: "", subject: "", body: "" });
  const [templateId, setTemplateId] = useState("none");
  const [variables, setVariables] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const sms = form.channel === "sms";
  const choices = templates.filter((t) => t.channel === form.channel);
  const template = choices.find((t) => t.id === templateId) ?? null;
  const cost = sms ? segments(form.body.trim()) : 1;
  const balance = credits ? (sms ? credits.sms : credits.email) : null;

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      await send.mutateAsync(
        template
          ? {
              channel: template.channel,
              to: form.to,
              template_id: template.id,
              variables: Object.fromEntries(
                template.placeholders.map((p) => [p, variables[p] ?? ""]),
              ),
            }
          : {
              channel: sms ? "sms" : "email",
              to: form.to,
              subject: sms ? undefined : form.subject,
              body: form.body,
            },
      );
      toast.success("Message queued");
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "The message couldn't be sent.");
    }
  };

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Send a message</DialogTitle>
          <DialogDescription>
            {balance === null
              ? "Messages use credits."
              : `${balance.toLocaleString("en-UG")} ${sms ? "SMS" : "email"} credits left.`}{" "}
            <Link className="underline" href={creditsHref}>
              Buy credits
            </Link>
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
              <FieldLabel htmlFor="msg-channel">Channel</FieldLabel>
              <OptionSelect
                id="msg-channel"
                value={form.channel}
                onValueChange={(channel) => {
                  setForm({ ...form, channel });
                  setTemplateId("none");
                }}
                options={[
                  { value: "sms", label: "SMS" },
                  { value: "email", label: "Email" },
                ]}
              />
            </Field>
            {choices.length > 0 ? (
              <Field>
                <FieldLabel htmlFor="msg-template">Template</FieldLabel>
                <OptionSelect
                  id="msg-template"
                  value={templateId}
                  onValueChange={(id) => {
                    setTemplateId(id);
                    setVariables({});
                  }}
                  options={[
                    { value: "none", label: "No template" },
                    ...choices.map((t) => ({ value: t.id, label: t.name })),
                  ]}
                />
              </Field>
            ) : null}
            <Field>
              <FieldLabel htmlFor="msg-to">{sms ? "Phone number" : "Email address"}</FieldLabel>
              <Input
                id="msg-to"
                type={sms ? "tel" : "email"}
                value={form.to}
                onChange={(e) => setForm({ ...form, to: e.target.value })}
                placeholder={sms ? "0772 123 456" : "customer@example.com"}
              />
            </Field>
            {template ? (
              <>
                {template.placeholders.map((p) => (
                  <Field key={p}>
                    <FieldLabel htmlFor={`msg-var-${p}`}>
                      {p.charAt(0).toUpperCase() + p.slice(1).replaceAll("_", " ")}
                    </FieldLabel>
                    <Input
                      id={`msg-var-${p}`}
                      maxLength={200}
                      value={variables[p] ?? ""}
                      onChange={(e) => setVariables({ ...variables, [p]: e.target.value })}
                    />
                  </Field>
                ))}
                <MessagePreviewPanel
                  scope={{ organizationId: organization.id }}
                  request={{ template_id: template.id, variables }}
                  note="Empty fields show example values here; fill them all to send."
                />
              </>
            ) : null}
            {sms || template ? null : (
              <Field>
                <FieldLabel htmlFor="msg-subject">Subject</FieldLabel>
                <Input
                  id="msg-subject"
                  maxLength={150}
                  value={form.subject}
                  onChange={(e) => setForm({ ...form, subject: e.target.value })}
                />
              </Field>
            )}
            {template ? null : (
              <Field>
                <FieldLabel htmlFor="msg-body">Message</FieldLabel>
                <Textarea
                  id="msg-body"
                  rows={5}
                  maxLength={1600}
                  value={form.body}
                  onChange={(e) => setForm({ ...form, body: e.target.value })}
                />
                <FieldDescription>
                  Uses {cost} {sms ? "SMS" : "email"} credit{cost === 1 ? "" : "s"}.
                  {sms ? " One credit per 160 characters (70 with emoji or accents)." : ""}
                </FieldDescription>
              </Field>
            )}
            {template ? null : (
              <MessagePreviewPanel
                scope={{ organizationId: organization.id }}
                request={
                  form.body.trim()
                    ? {
                        channel: sms ? "sms" : "email",
                        subject: sms ? undefined : form.subject || "(no subject)",
                        body: form.body,
                      }
                    : null
                }
              />
            )}
            <DialogFooter>
              <Button type="button" variant="outline" onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" disabled={send.isPending}>
                {send.isPending ? <Spinner data-icon="inline-start" /> : null}
                Send
              </Button>
            </DialogFooter>
          </FieldGroup>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function MessageSheet({ id, onClose }: { id: string; onClose: () => void }) {
  const { organization } = useActiveMembership();
  const message = useMessage(organization.id, id).data;
  return (
    <Sheet open onOpenChange={(o) => !o && onClose()}>
      <SheetContent className="overflow-y-auto">
        <SheetHeader>
          <SheetTitle>
            {message?.subject ?? (message?.channel === "email" ? "Email" : "SMS")}
          </SheetTitle>
          <SheetDescription>
            {message ? (
              <>
                To <span className="font-mono">{message.recipient}</span> · {message.credits} credit
                {message.credits === 1 ? "" : "s"}
              </>
            ) : null}
          </SheetDescription>
        </SheetHeader>
        {message ? (
          <div className="grid gap-6 px-4 pb-6">
            <StepTrail message={message} />
            {message.failure_reason ? (
              <Alert variant="destructive">
                <AlertDescription>{message.failure_reason}</AlertDescription>
              </Alert>
            ) : null}
            <section className="grid gap-2">
              <h3 className="text-ui font-medium">Message</h3>
              <p className="whitespace-pre-wrap rounded-md border border-border p-3 text-body">
                {message.body}
              </p>
            </section>
          </div>
        ) : (
          <Skeleton className="mx-4 h-40" />
        )}
      </SheetContent>
    </Sheet>
  );
}

/** Submitted → Accepted → Delivered, with when each step happened. */
function StepTrail({ message }: { message: MessageDetail }) {
  const at = (status: string) => message.events.find((e) => e.status === status);
  const failed = at("failed");
  const steps = [
    { status: "queued", label: "Submitted", hint: "Kivanta took the message and its credits." },
    { status: "sent", label: "Accepted", hint: "The provider accepted it for delivery." },
    { status: "delivered", label: "Delivered", hint: "The provider reported it delivered." },
  ];
  return (
    <ol className="grid gap-3" aria-label="Delivery steps">
      {steps.map((step) => {
        const event = at(step.status);
        return (
          <li key={step.status} className="grid gap-0.5">
            <StatusText tone={event ? "on" : "off"}>{step.label}</StatusText>
            <span className="pl-[15px] text-caption text-muted-foreground">
              {event ? formatDateTime(event.created_at) : step.hint}
            </span>
          </li>
        );
      })}
      {failed ? (
        <li className="grid gap-0.5">
          <StatusText tone="blocked">Failed</StatusText>
          <span className="pl-[15px] text-caption text-muted-foreground">
            {formatDateTime(failed.created_at)}
            {failed.detail ? ` · ${failed.detail}` : ""}
          </span>
        </li>
      ) : null}
    </ol>
  );
}
