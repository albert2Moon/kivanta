"use client";

import type { PaymentLink } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { Copy, Link2, Plus, QrCode as QrIcon } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { OptionSelect } from "@/components/kivanta/option-select";
import { PageHeader } from "@/components/kivanta/page-header";
import { StateLabel } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Amount } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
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
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { QrCode } from "@/features/business-payments/qr-code";
import {
  linkUrl,
  useBranches,
  usePaymentLinkMutations,
  usePaymentLinks,
} from "@/features/business-payments/queries";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";

export async function copyLink(slug: string) {
  await navigator.clipboard.writeText(linkUrl(slug));
  toast.success("Link copied");
}

/** Shows a link's QR code and address, ready to print or share. */
export function QrDialog({ link, onClose }: { link: PaymentLink | null; onClose: () => void }) {
  return (
    <Dialog open={link !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{link?.title}</DialogTitle>
          <DialogDescription>
            Customers scan this with their phone camera to pay. Print it or show it on a screen.
          </DialogDescription>
        </DialogHeader>
        {link ? (
          <div className="grid justify-items-center gap-3">
            <QrCode value={linkUrl(link.slug)} label={`QR code for ${link.title}`} />
            <code className="font-mono text-code break-all text-muted-foreground">
              {linkUrl(link.slug)}
            </code>
          </div>
        ) : null}
        <DialogFooter>
          <Button variant="outline" onClick={() => link && copyLink(link.slug)}>
            <Copy data-icon="inline-start" /> Copy link
          </Button>
          <Button onClick={() => window.print()}>Print</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function PaymentLinksView() {
  const { organization } = useActiveMembership();
  const verified = organization.verification_status === "verified";
  const canCreate = useCan("payments.create");
  const links = usePaymentLinks(organization.id);
  const { setStatus } = usePaymentLinkMutations(organization.id);
  const [createOpen, setCreateOpen] = useState(false);
  const [qr, setQr] = useState<PaymentLink | null>(null);
  const items = links.data?.filter((l) => l.purpose === "link") ?? [];

  const columns = useMemo<ColumnDef<PaymentLink, unknown>[]>(
    () => [
      {
        accessorKey: "title",
        header: "Title",
        cell: ({ row }) => (
          <div className="min-w-0">
            <span className="font-medium">{row.original.title}</span>
            {row.original.description ? (
              <p className="truncate text-caption text-muted-foreground">
                {row.original.description}
              </p>
            ) : null}
          </div>
        ),
      },
      {
        id: "amount",
        accessorFn: (l) => l.amount_minor ?? 0,
        header: "Amount",
        meta: { numeric: true },
        cell: ({ row }) =>
          row.original.amount_minor ? (
            <Amount value={row.original.amount_minor} />
          ) : (
            <span className="text-muted-foreground">Customer enters</span>
          ),
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <StateLabel state={row.original.status} />,
      },
      {
        id: "actions",
        header: () => <span className="sr-only">Actions</span>,
        enableSorting: false,
        cell: ({ row }) => (
          <div className="flex justify-end gap-1">
            <Button size="sm" variant="ghost" onClick={() => copyLink(row.original.slug)}>
              <Copy data-icon="inline-start" /> Copy
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setQr(row.original)}>
              <QrIcon data-icon="inline-start" /> QR
            </Button>
            {canCreate ? (
              <Button
                size="sm"
                variant="ghost"
                onClick={async () => {
                  const next = row.original.status === "active" ? "disabled" : "active";
                  try {
                    await setStatus.mutateAsync({ linkId: row.original.id, status: next });
                    toast.success(next === "active" ? "Link enabled" : "Link disabled");
                  } catch (err) {
                    toast.error(err instanceof Error ? err.message : "Couldn't change the link.");
                  }
                }}
              >
                {row.original.status === "active" ? "Disable" : "Enable"}
              </Button>
            ) : null}
          </div>
        ),
      },
    ],
    [canCreate, setStatus],
  );

  const createButton = canCreate ? (
    <Button onClick={() => setCreateOpen(true)}>
      <Plus data-icon="inline-start" /> Create payment link
    </Button>
  ) : null;

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Payment links"
        label={verified ? undefined : <TestDataLabel />}
        description="Share a link by WhatsApp, SMS or email. The customer opens it, enters their number and approves on their phone."
        actions={items.length > 0 ? createButton : null}
      />
      {links.isPending ? (
        <Skeleton className="h-32" />
      ) : links.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{links.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={items}
          density="comfortable"
          empty={
            <Empty className="border border-border">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Link2 />
                </EmptyMedia>
                <EmptyTitle>No payment links</EmptyTitle>
                <EmptyDescription>
                  Create one for a product, a fee or an amount the customer chooses.
                </EmptyDescription>
              </EmptyHeader>
              {createButton ? <EmptyContent>{createButton}</EmptyContent> : null}
            </Empty>
          }
        />
      )}
      <CreateLinkDialog
        open={createOpen}
        onOpenChange={setCreateOpen}
        onCreated={(link) => {
          setCreateOpen(false);
          setQr(link);
        }}
      />
      <QrDialog link={qr} onClose={() => setQr(null)} />
    </div>
  );
}

function CreateLinkDialog({
  open,
  onOpenChange,
  onCreated,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onCreated: (link: PaymentLink) => void;
}) {
  const { organization } = useActiveMembership();
  const branches = useBranches(organization.id);
  const { create } = usePaymentLinkMutations(organization.id);
  const [form, setForm] = useState({ title: "", description: "", amount: "", branch: "none" });
  const [error, setError] = useState<string | null>(null);
  const activeBranches = branches.data?.filter((b) => b.status === "active") ?? [];
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (form.title.trim().length < 2) return setError("Give the link a title.");
    const raw = form.amount.replace(/[,\s]/g, "");
    const amount = raw ? Number(raw) : undefined;
    if (amount !== undefined && (!Number.isInteger(amount) || amount < 1))
      return setError("Enter the amount in shillings, or leave it empty.");
    try {
      const link = await create.mutateAsync({
        title: form.title.trim(),
        description: form.description.trim() || undefined,
        amount_minor: amount,
        branch_id: form.branch === "none" ? undefined : form.branch,
      });
      setForm({ title: "", description: "", amount: "", branch: "none" });
      onCreated(link);
      toast.success("Payment link created");
    } catch (err) {
      setError(err instanceof Error ? err.message : "The link couldn't be created.");
    }
  };
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Create payment link</DialogTitle>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <Field>
              <FieldLabel htmlFor="link-title">Title</FieldLabel>
              <Input
                id="link-title"
                maxLength={80}
                value={form.title}
                onChange={(e) => setForm({ ...form, title: e.target.value })}
                placeholder="School fees, term 1"
                autoFocus
              />
            </Field>
            <Field>
              <FieldLabel htmlFor="link-amount">Amount (UGX)</FieldLabel>
              <Input
                id="link-amount"
                inputMode="numeric"
                value={form.amount}
                onChange={(e) => setForm({ ...form, amount: e.target.value })}
                placeholder="150,000"
              />
              <FieldDescription>Leave empty to let the customer enter the amount.</FieldDescription>
            </Field>
            <Field>
              <FieldLabel htmlFor="link-description">Description</FieldLabel>
              <Input
                id="link-description"
                maxLength={160}
                value={form.description}
                onChange={(e) => setForm({ ...form, description: e.target.value })}
              />
              <FieldDescription>Optional. Shown to the customer.</FieldDescription>
            </Field>
            {activeBranches.length > 0 ? (
              <Field>
                <FieldLabel htmlFor="link-branch">Branch</FieldLabel>
                <OptionSelect
                  id="link-branch"
                  value={form.branch}
                  onValueChange={(branch) => setForm({ ...form, branch })}
                  options={[
                    { value: "none", label: "No branch" },
                    ...activeBranches.map((b) => ({ value: b.id, label: b.name })),
                  ]}
                />
              </Field>
            ) : null}
          </FieldGroup>
          <DialogFooter className="mt-6">
            <Button variant="outline" type="button" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={create.isPending}>
              {create.isPending ? <Spinner data-icon="inline-start" /> : null}
              Create link
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
