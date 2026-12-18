"use client";

import type { MessageTemplate } from "@kivanta/api-client";
import { Eye, FileText, Pencil, Plus, Trash2 } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { useState } from "react";
import { toast } from "sonner";

import { OptionSelect } from "@/components/kivanta/option-select";
import { Alert, AlertDescription } from "@/components/ui/alert";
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
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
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
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { Textarea } from "@/components/ui/textarea";
import { MessagePreviewPanel, type PreviewScope } from "@/features/notifications/message-preview";
import {
  type TemplateInput,
  useDeleteTemplate,
  useMessageTemplates,
  useSaveTemplate,
} from "@/features/notifications/queries";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";

const channelLabel = (c: string) => (c === "sms" ? "SMS" : "Email");

/**
 * Kivanta's default templates (everyone) and the organisation's own (plans
 * with custom templates). Each can be previewed as the customer will see it.
 */
export function TemplatesCard({ billingHref }: { billingHref: Route }) {
  const { organization } = useActiveMembership();
  const canManage = useCan("notifications.manage");
  const library = useMessageTemplates(organization.id);
  const remove = useDeleteTemplate(organization.id);
  const save = useSaveTemplate(organization.id);
  const [editing, setEditing] = useState<MessageTemplate | "new" | null>(null);
  const [deleting, setDeleting] = useState<MessageTemplate | null>(null);
  const [viewing, setViewing] = useState<MessageTemplate | null>(null);
  const scope: PreviewScope = { organizationId: organization.id };
  const custom = library.data?.custom_templates ?? false;
  const plans = library.data?.plans_with_custom_templates ?? [];
  const defaults = library.data?.templates.filter((t) => t.kivanta_default) ?? [];
  const own = library.data?.templates.filter((t) => !t.kivanta_default) ?? [];

  const row = (t: MessageTemplate) => (
    <li key={t.id} className="flex items-start justify-between gap-4 p-3">
      <div className="grid min-w-0 gap-1">
        <span className="text-ui font-medium">
          {t.name}{" "}
          <span className="text-caption text-muted-foreground">· {channelLabel(t.channel)}</span>
        </span>
        <span className="truncate text-caption text-muted-foreground">{t.body}</span>
      </div>
      <div className="flex shrink-0 gap-1">
        <Button
          variant="ghost"
          size="icon"
          aria-label={`Preview ${t.name}`}
          onClick={() => setViewing(t)}
        >
          <Eye />
        </Button>
        {canManage && !t.kivanta_default && custom ? (
          <Button
            variant="ghost"
            size="icon"
            aria-label={`Edit ${t.name}`}
            onClick={() => setEditing(t)}
          >
            <Pencil />
          </Button>
        ) : null}
        {canManage && !t.kivanta_default ? (
          <Button
            variant="ghost"
            size="icon"
            aria-label={`Delete ${t.name}`}
            onClick={() => setDeleting(t)}
          >
            <Trash2 />
          </Button>
        ) : null}
      </div>
    </li>
  );

  return (
    <Card>
      <CardHeader>
        <CardTitle>Templates</CardTitle>
        <CardDescription>
          Ready-made SMS and email text with placeholders like {"{{customer_name}}"}, filled in when
          you send. Preview any template to see exactly what your customer gets.
        </CardDescription>
        {canManage && custom ? (
          <CardAction>
            <Button variant="outline" onClick={() => setEditing("new")}>
              <Plus data-icon="inline-start" /> New template
            </Button>
          </CardAction>
        ) : null}
      </CardHeader>
      <CardContent className="grid gap-6">
        {library.isPending ? (
          <Skeleton className="h-16" />
        ) : library.isError ? (
          <Alert variant="destructive">
            <AlertDescription>{library.error.message}</AlertDescription>
          </Alert>
        ) : (
          <>
            <section className="grid gap-2">
              <h3 className="text-ui font-medium">Kivanta templates</h3>
              {defaults.length === 0 ? (
                <p className="text-caption text-muted-foreground">None yet.</p>
              ) : (
                <ul className="divide-y divide-border rounded-md border border-border">
                  {defaults.map(row)}
                </ul>
              )}
            </section>
            <section className="grid gap-2">
              <h3 className="text-ui font-medium">Your templates</h3>
              {!custom ? (
                <p className="text-caption text-muted-foreground">
                  Writing your own templates is part of the {plans.join(" and ")} plan
                  {plans.length === 1 ? "" : "s"}.{" "}
                  <Link className="underline" href={billingHref}>
                    Change plan
                  </Link>
                </p>
              ) : null}
              {own.length === 0 ? (
                custom ? (
                  <Empty className="border border-border">
                    <EmptyHeader>
                      <EmptyMedia variant="icon">
                        <FileText />
                      </EmptyMedia>
                      <EmptyTitle>No templates of your own yet</EmptyTitle>
                      <EmptyDescription>Templates you write appear here.</EmptyDescription>
                    </EmptyHeader>
                  </Empty>
                ) : null
              ) : (
                <ul className="divide-y divide-border rounded-md border border-border">
                  {own.map(row)}
                </ul>
              )}
            </section>
          </>
        )}
      </CardContent>
      {editing ? (
        <TemplateDialog
          scope={scope}
          template={editing === "new" ? null : editing}
          pending={save.isPending}
          onSave={(body) =>
            save.mutateAsync({ id: editing === "new" ? undefined : editing.id, body })
          }
          onClose={() => setEditing(null)}
        />
      ) : null}
      {viewing ? (
        <Dialog open onOpenChange={(o) => !o && setViewing(null)}>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>{viewing.name}</DialogTitle>
              <DialogDescription>
                {viewing.placeholders.length
                  ? "Shown with example values; you fill in the real ones when you send."
                  : "Exactly as it is sent."}
              </DialogDescription>
            </DialogHeader>
            <MessagePreviewPanel scope={scope} request={{ template_id: viewing.id }} />
          </DialogContent>
        </Dialog>
      ) : null}
      <AlertDialog open={deleting !== null} onOpenChange={(o) => !o && setDeleting(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete this template?</AlertDialogTitle>
            <AlertDialogDescription>
              “{deleting?.name}” can no longer be used. Messages already sent are not changed.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={remove.isPending}
              onClick={async () => {
                if (!deleting) return;
                try {
                  await remove.mutateAsync(deleting.id);
                  toast.success("Template deleted");
                } catch (err) {
                  toast.error(err instanceof Error ? err.message : "Couldn't delete the template.");
                }
                setDeleting(null);
              }}
            >
              Delete
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </Card>
  );
}

/** Add or edit a template, with a live preview; `onSave` sends it to the API. */
export function TemplateDialog({
  scope,
  template,
  pending,
  onSave,
  onClose,
  description,
  title,
}: {
  scope: PreviewScope;
  template: MessageTemplate | null;
  pending: boolean;
  onSave: (body: TemplateInput) => Promise<unknown>;
  onClose: () => void;
  description?: React.ReactNode;
  title?: string;
}) {
  const [form, setForm] = useState({
    name: template?.name ?? "",
    channel: template?.channel ?? "sms",
    subject: template?.subject ?? "",
    body: template?.body ?? "",
  });
  const [error, setError] = useState<string | null>(null);
  const sms = form.channel === "sms";

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      await onSave({
        name: form.name,
        channel: sms ? "sms" : "email",
        subject: sms ? undefined : form.subject,
        body: form.body,
      });
      toast.success(template ? "Template saved" : "Template added");
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "The template couldn't be saved.");
    }
  };

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{title ?? (template ? "Edit template" : "New template")}</DialogTitle>
          <DialogDescription>
            {description ? <>{description} </> : null}
            Placeholders are lowercase words in double braces: {"{{customer_name}}"},{" "}
            {"{{invoice_number}}"}, {"{{amount}}"}, {"{{due_date}}"}, {"{{pay_link}}"},{" "}
            {"{{business}}"} or your own.
          </DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <div className="grid gap-6 sm:grid-cols-2">
            <FieldGroup>
              {error ? (
                <Alert variant="destructive">
                  <AlertDescription>{error}</AlertDescription>
                </Alert>
              ) : null}
              <Field>
                <FieldLabel htmlFor="tpl-name">Name</FieldLabel>
                <Input
                  id="tpl-name"
                  maxLength={80}
                  value={form.name}
                  onChange={(e) => setForm({ ...form, name: e.target.value })}
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="tpl-channel">Channel</FieldLabel>
                <OptionSelect
                  id="tpl-channel"
                  value={form.channel}
                  onValueChange={(channel) =>
                    setForm({ ...form, channel: channel as "sms" | "email" })
                  }
                  options={[
                    { value: "sms", label: "SMS" },
                    { value: "email", label: "Email" },
                  ]}
                />
              </Field>
              {sms ? null : (
                <Field>
                  <FieldLabel htmlFor="tpl-subject">Subject</FieldLabel>
                  <Input
                    id="tpl-subject"
                    maxLength={150}
                    value={form.subject}
                    onChange={(e) => setForm({ ...form, subject: e.target.value })}
                  />
                </Field>
              )}
              <Field>
                <FieldLabel htmlFor="tpl-body">Message</FieldLabel>
                <Textarea
                  id="tpl-body"
                  rows={6}
                  maxLength={1600}
                  value={form.body}
                  onChange={(e) => setForm({ ...form, body: e.target.value })}
                  placeholder="Hi {{customer_name}}, invoice {{invoice_number}} for UGX {{amount}} is due on {{due_date}}."
                />
                <FieldDescription>
                  SMS credits are counted on the filled-in text when it is sent.
                </FieldDescription>
              </Field>
            </FieldGroup>
            <MessagePreviewPanel
              scope={scope}
              label="What the customer gets"
              note="Example values fill the placeholders here."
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
          </div>
          <DialogFooter className="mt-6">
            <Button type="button" variant="outline" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={pending}>
              {pending ? <Spinner data-icon="inline-start" /> : null}
              Save
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
