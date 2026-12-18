"use client";

import type { MessageTemplate } from "@kivanta/api-client";
import { FileText, Pencil, Plus, Trash2 } from "lucide-react";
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
import {
  useDeleteTemplate,
  useMessageTemplates,
  useSaveTemplate,
  type TemplateInput,
} from "@/features/notifications/queries";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";

/** Saved SMS and email text with {{placeholders}}, used from the send dialog. */
export function TemplatesCard() {
  const { organization } = useActiveMembership();
  const canManage = useCan("notifications.manage");
  const templates = useMessageTemplates(organization.id);
  const remove = useDeleteTemplate(organization.id);
  const save = useSaveTemplate(organization.id);
  const [editing, setEditing] = useState<MessageTemplate | "new" | null>(null);
  const [deleting, setDeleting] = useState<MessageTemplate | null>(null);

  return (
    <Card>
      <CardHeader>
        <CardTitle>Templates</CardTitle>
        <CardDescription>
          Save text you send often. Write placeholders like {"{{customer_name}}"} and fill them in
          when you send.
        </CardDescription>
        {canManage ? (
          <CardAction>
            <Button variant="outline" onClick={() => setEditing("new")}>
              <Plus data-icon="inline-start" /> New template
            </Button>
          </CardAction>
        ) : null}
      </CardHeader>
      <CardContent>
        {templates.isPending ? (
          <Skeleton className="h-16" />
        ) : templates.isError ? (
          <Alert variant="destructive">
            <AlertDescription>{templates.error.message}</AlertDescription>
          </Alert>
        ) : templates.data.length === 0 ? (
          <Empty className="border border-border">
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <FileText />
              </EmptyMedia>
              <EmptyTitle>No templates yet</EmptyTitle>
              <EmptyDescription>Templates you save appear here.</EmptyDescription>
            </EmptyHeader>
          </Empty>
        ) : (
          <ul className="divide-y divide-border rounded-md border border-border">
            {templates.data.map((t) => (
              <li key={t.id} className="flex items-start justify-between gap-4 p-3">
                <div className="grid min-w-0 gap-1">
                  <span className="text-ui font-medium">
                    {t.name}{" "}
                    <span className="text-caption text-muted-foreground">
                      · {t.channel === "sms" ? "SMS" : "Email"}
                    </span>
                  </span>
                  <span className="truncate text-caption text-muted-foreground">{t.body}</span>
                </div>
                {canManage ? (
                  <div className="flex shrink-0 gap-1">
                    <Button
                      variant="ghost"
                      size="icon"
                      aria-label={`Edit ${t.name}`}
                      onClick={() => setEditing(t)}
                    >
                      <Pencil />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      aria-label={`Delete ${t.name}`}
                      onClick={() => setDeleting(t)}
                    >
                      <Trash2 />
                    </Button>
                  </div>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </CardContent>
      {editing ? (
        <TemplateDialog
          template={editing === "new" ? null : editing}
          pending={save.isPending}
          onSave={(body) =>
            save.mutateAsync({ id: editing === "new" ? undefined : editing.id, body })
          }
          onClose={() => setEditing(null)}
        />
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

/** Add or edit a template; `onSave` sends it to the API (business or Control). */
export function TemplateDialog({
  template,
  pending,
  onSave,
  onClose,
  description,
}: {
  template: MessageTemplate | null;
  pending: boolean;
  onSave: (body: TemplateInput) => Promise<unknown>;
  onClose: () => void;
  description?: React.ReactNode;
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
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{template ? "Edit template" : "New template"}</DialogTitle>
          <DialogDescription>
            {description ? <>{description} </> : null}
            Placeholders are lowercase words in double braces, such as {"{{customer_name}}"} or{" "}
            {"{{amount}}"}.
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
                rows={5}
                maxLength={1600}
                value={form.body}
                onChange={(e) => setForm({ ...form, body: e.target.value })}
                placeholder="Hi {{customer_name}}, invoice {{invoice_number}} for UGX {{amount}} is due on {{due_date}}."
              />
              <FieldDescription>
                SMS credits are counted on the filled-in text when you send.
              </FieldDescription>
            </Field>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" disabled={pending}>
                {pending ? <Spinner data-icon="inline-start" /> : null}
                Save
              </Button>
            </DialogFooter>
          </FieldGroup>
        </form>
      </DialogContent>
    </Dialog>
  );
}
