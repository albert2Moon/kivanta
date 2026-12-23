"use client";

import { ApiRequestError, type Schemas, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { ColumnDef } from "@tanstack/react-table";
import { FolderOpen, MessageSquare, Plus } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { KpiRow } from "@/components/kivanta/kpi-row";
import { OptionSelect } from "@/components/kivanta/option-select";
import { StatusText, type StatusTone } from "@/components/kivanta/status-text";
import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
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
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";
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
import { useStaff } from "@/features/admin/staff-context";
import { EnvironmentBadge } from "@/features/organizations/status";
import { PaymentDetailSheet, badgeStatus } from "@/features/payments/transactions-view";
import { browserApi } from "@/lib/api/browser";
import { formatDateTimeEat, formatRelativeDay } from "@/lib/format";

type CaseRow = Schemas["CaseRow"];
type CaseDetail = Schemas["CaseDetail"];
type WorkTarget = Schemas["WorkTarget"];
type WorkSummary = Schemas["WorkSummary"];
type MyWorkItem = Schemas["MyWorkItem"];
type NewCase = Schemas["NewCase"];

async function ensureOk(result: { error?: unknown; response: Response }) {
  if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
}

export const categoryLabel: Record<Schemas["CaseCategory"], string> = {
  payment_not_received: "Payment not received",
  wrong_amount: "Wrong amount",
  refund_request: "Refund request",
  fraud_report: "Fraud report",
  payout_problem: "Payout problem",
  account_access: "Account access",
  other: "Other",
};

const channelLabel: Record<Schemas["CaseChannel"], string> = {
  phone: "Phone call",
  email: "Email",
  sms: "SMS",
  whatsapp: "WhatsApp",
  in_person: "In person",
  other: "Other",
};

const priorityLabel: Record<Schemas["CasePriority"], string> = {
  urgent: "Urgent",
  high: "High",
  normal: "Normal",
  low: "Low",
};

const statusLabel: Record<Schemas["CaseStatus"], string> = {
  open: "Open",
  waiting_on_business: "Waiting on the business",
  waiting_on_customer: "Waiting on the customer",
  resolved: "Resolved",
};

const targetLabel: Record<WorkTarget, string> = {
  case: "Case",
  verification: "Verification",
  risk_flag: "Risk flag",
  payout: "Payout",
  refund: "Refund",
};

const options = <K extends string>(labels: Record<K, string>) =>
  (Object.keys(labels) as K[]).map((value) => ({ value, label: labels[value] }));

function CaseStatusText({ status }: { status: Schemas["CaseStatus"] }) {
  const tone: StatusTone = status === "resolved" ? "off" : "on";
  return <StatusText tone={tone}>{statusLabel[status]}</StatusText>;
}

function PriorityText({ priority }: { priority: Schemas["CasePriority"] }) {
  // Only urgent is coloured: it is the one that needs someone now.
  const tone: StatusTone = priority === "urgent" ? "blocked" : priority === "low" ? "off" : "on";
  return <StatusText tone={tone}>{priorityLabel[priority]}</StatusText>;
}

const caseHref = (id: string) => `/admin/cases/${id}` as Route;

/* ------------------------------------------------------------ work panel */

function useAssignees() {
  return useQuery({
    queryKey: ["admin", "work", "assignees"],
    staleTime: 5 * 60_000,
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/work/assignees")),
  });
}

/**
 * Who is working an item, and its staff notes. Used on case and verification
 * pages and in the queue sheet. Assigning or noting never decides the item.
 */
export function WorkPanel({ target, id }: { target: WorkTarget; id: string }) {
  const staff = useStaff();
  const canManage = staff.can("platform.cases.manage");
  const currentUserId = staff.userId;
  const queryClient = useQueryClient();
  const [note, setNote] = useState("");
  const key = ["admin", "work", target, id];
  const work = useQuery({
    queryKey: key,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/work/{target_type}/{target_id}", {
          params: { path: { target_type: target, target_id: id } },
        }),
      ),
  });
  const assignees = useAssignees();
  const refresh = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: ["admin", "work"] }),
      queryClient.invalidateQueries({ queryKey: ["admin", "cases"] }),
    ]);
  const assign = useMutation({
    mutationFn: async (assignedTo: string | null) =>
      ensureOk(
        await browserApi.PUT("/v1/admin/work/{target_type}/{target_id}/assignee", {
          params: { path: { target_type: target, target_id: id } },
          body: { assigned_to: assignedTo },
        }),
      ),
    onSuccess: async (_, assignedTo) => {
      toast.success(assignedTo ? "Assigned" : "Unassigned");
      await refresh();
    },
    onError: (e) => toast.error(e.message),
  });
  const addNote = useMutation({
    mutationFn: async () =>
      ensureOk(
        await browserApi.POST("/v1/admin/work/{target_type}/{target_id}/notes", {
          params: { path: { target_type: target, target_id: id } },
          body: { body: note },
        }),
      ),
    onSuccess: async () => {
      setNote("");
      await refresh();
    },
    onError: (e) => toast.error(e.message),
  });

  if (work.isPending) return <Skeleton className="h-40" />;
  if (work.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{work.error.message}</AlertDescription>
      </Alert>
    );
  const assignment = work.data.assignment;
  const assigneeOptions = [
    { value: "none", label: "Nobody" },
    ...(assignees.data ?? []).map((a) => ({
      value: a.user_id,
      label: a.user_id === currentUserId ? `${a.full_name} (you)` : a.full_name,
    })),
  ];
  return (
    <div className="grid gap-5">
      <Field>
        <FieldLabel htmlFor={`assignee-${id}`}>Assigned to</FieldLabel>
        {canManage ? (
          <div className="flex gap-2">
            <div className="min-w-0 flex-1">
              <OptionSelect
                id={`assignee-${id}`}
                value={assignment?.assigned_to ?? "none"}
                onValueChange={(v) => assign.mutate(v === "none" ? null : v)}
                options={assigneeOptions}
                disabled={assign.isPending}
              />
            </div>
            {assignment?.assigned_to !== currentUserId ? (
              <Button
                variant="outline"
                disabled={assign.isPending}
                onClick={() => assign.mutate(currentUserId)}
              >
                Assign to me
              </Button>
            ) : null}
          </div>
        ) : (
          <p className="text-ui">{assignment?.assigned_to_name ?? "Nobody"}</p>
        )}
        <FieldDescription>
          {assignment
            ? `By ${assignment.assigned_by_name}, ${formatDateTimeEat(assignment.assigned_at)}. `
            : ""}
          Someone assigned by a colleague gets an email.
        </FieldDescription>
      </Field>
      <section className="grid gap-3" aria-label="Staff notes">
        <h3 className="text-ui font-medium">Staff notes</h3>
        {work.data.notes.length === 0 ? (
          <p className="text-ui text-muted-foreground">No notes yet.</p>
        ) : (
          <ol className="grid gap-3">
            {work.data.notes.map((n) => (
              <li key={n.id} className="grid gap-1 rounded-md border border-border bg-card p-3">
                <p className="text-caption text-muted-foreground">
                  {n.author_name} · {formatDateTimeEat(n.created_at)}
                </p>
                <p className="text-ui whitespace-pre-wrap">{n.body}</p>
              </li>
            ))}
          </ol>
        )}
        {canManage ? (
          <form
            className="grid gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              if (note.trim()) addNote.mutate();
            }}
          >
            <Field>
              <FieldLabel htmlFor={`note-${id}`} className="sr-only">
                Add a note
              </FieldLabel>
              <Textarea
                id={`note-${id}`}
                rows={3}
                maxLength={2000}
                value={note}
                onChange={(e) => setNote(e.target.value)}
                placeholder="What you checked, who you spoke to, what's next"
              />
              <FieldDescription>
                Only Kivanta staff see notes. They can&apos;t be edited or deleted.
              </FieldDescription>
            </Field>
            <div>
              <Button type="submit" size="sm" disabled={addNote.isPending || !note.trim()}>
                {addNote.isPending ? <Spinner data-icon="inline-start" /> : null}
                Add note
              </Button>
            </div>
          </form>
        ) : null}
      </section>
    </div>
  );
}

/* ------------------------------------------------- queue assignee column */

/** Assignee and note count for each item of a kind, for queue tables. */
export function useWorkSummaries(target: WorkTarget) {
  const summaries = useQuery({
    queryKey: ["admin", "work", target, "summaries"],
    refetchInterval: 60_000,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/work/{target_type}", {
          params: { path: { target_type: target } },
        }),
      ),
  });
  return useMemo(() => {
    const byId = new Map<string, WorkSummary>();
    for (const s of summaries.data ?? []) byId.set(s.target_id, s);
    return byId;
  }, [summaries.data]);
}

function AssigneeSummary({ summary }: { summary?: WorkSummary }) {
  return (
    <span className="inline-flex items-center gap-2 text-ui">
      <span className={summary?.assigned_to_name ? "" : "text-muted-foreground"}>
        {summary?.assigned_to_name ?? "Unassigned"}
      </span>
      {summary && summary.note_count > 0 ? (
        <span className="inline-flex items-center gap-1 text-caption text-muted-foreground">
          <MessageSquare aria-hidden className="size-3.5" />
          {summary.note_count}
          <span className="sr-only">{summary.note_count === 1 ? "note" : "notes"}</span>
        </span>
      ) : null}
    </span>
  );
}

/**
 * Adds an "Assigned to" column to a queue table; the cell opens a sheet with
 * the item's assignee and notes.
 */
export function useWorkColumn<T>({
  target,
  idOf,
  titleOf,
}: {
  target: WorkTarget;
  idOf: (row: T) => string;
  titleOf: (row: T) => string;
}) {
  const summaries = useWorkSummaries(target);
  const [open, setOpen] = useState<{ id: string; title: string } | null>(null);
  const column = useMemo<ColumnDef<T, unknown>>(
    () => ({
      id: "assignee",
      accessorFn: (row) => summaries.get(idOf(row))?.assigned_to_name ?? "",
      header: "Assigned to",
      cell: ({ row }) => (
        <Button
          variant="ghost"
          size="sm"
          className="-ml-2 h-auto py-1"
          onClick={() => setOpen({ id: idOf(row.original), title: titleOf(row.original) })}
        >
          <AssigneeSummary summary={summaries.get(idOf(row.original))} />
        </Button>
      ),
    }),
    [summaries, idOf, titleOf],
  );
  const sheet = (
    <Sheet open={open !== null} onOpenChange={(o) => !o && setOpen(null)}>
      <SheetContent className="overflow-y-auto">
        <SheetHeader>
          <SheetTitle>{open?.title}</SheetTitle>
          <SheetDescription>
            {targetLabel[target]}: who is working it, and notes for the team.
          </SheetDescription>
        </SheetHeader>
        {open ? (
          <div className="px-4 pb-6">
            <WorkPanel target={target} id={open.id} />
          </div>
        ) : null}
      </SheetContent>
    </Sheet>
  );
  return { column, sheet };
}

/* ----------------------------------------------------------------- cases */

const viewOptions = [
  { value: "active", label: "Not resolved" },
  { value: "resolved", label: "Resolved" },
  { value: "all", label: "All cases" },
];

const assigneeFilterOptions = [
  { value: "anyone", label: "Anyone's" },
  { value: "me", label: "Mine" },
  { value: "unassigned", label: "Unassigned" },
];

export function CasesControl({
  organizationId,
}: {
  /** Only this organisation's cases, e.g. on its Control page. */
  organizationId?: string;
}) {
  const canManage = useStaff().can("platform.cases.manage");
  const [view, setView] = useState("active");
  const [assignee, setAssignee] = useState("anyone");
  const [q, setQ] = useState("");
  const [logging, setLogging] = useState(false);
  const cases = useQuery({
    queryKey: ["admin", "cases", view, assignee, q.trim(), organizationId ?? ""],
    refetchInterval: 60_000,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/cases", {
          params: {
            query: {
              view: view as Schemas["CaseView"],
              assignee: assignee as Schemas["AssigneeFilter"],
              q: q.trim() || undefined,
              organization_id: organizationId,
            },
          },
        }),
      ),
  });
  const columns = useMemo<ColumnDef<CaseRow, unknown>[]>(
    () => [
      {
        accessorKey: "reference",
        header: "Case",
        cell: ({ row }) => (
          <div className="grid">
            <Link
              href={caseHref(row.original.id)}
              className="font-medium hover:text-primary hover:underline"
            >
              {row.original.subject}
            </Link>
            <span className="text-caption text-muted-foreground">
              <span className="font-mono">{row.original.reference}</span> ·{" "}
              {categoryLabel[row.original.category]}
            </span>
          </div>
        ),
      },
      { accessorKey: "contact_name", header: "From" },
      ...(organizationId
        ? []
        : [
            {
              accessorKey: "organization_name",
              header: "Organisation",
              cell: ({ row }: { row: { original: CaseRow } }) =>
                row.original.organization_id && row.original.organization_name ? (
                  <Link
                    href={`/admin/organizations/${row.original.organization_id}` as Route}
                    className="hover:text-primary hover:underline"
                  >
                    {row.original.organization_name}
                  </Link>
                ) : (
                  <span className="text-muted-foreground">—</span>
                ),
            } satisfies ColumnDef<CaseRow, unknown>,
          ]),
      {
        accessorKey: "priority",
        header: "Priority",
        cell: ({ row }) => <PriorityText priority={row.original.priority} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <CaseStatusText status={row.original.status} />,
      },
      {
        id: "assignee",
        accessorFn: (r) => r.assigned_to_name ?? "",
        header: "Assigned to",
        cell: ({ row }) => (
          <AssigneeSummary
            summary={{
              target_id: row.original.id,
              assigned_to: row.original.assigned_to,
              assigned_to_name: row.original.assigned_to_name,
              note_count: row.original.note_count,
            }}
          />
        ),
      },
      {
        accessorKey: "updated_at",
        header: "Updated",
        meta: { numeric: true },
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatRelativeDay(row.original.updated_at)}
          </span>
        ),
      },
    ],
    [organizationId],
  );
  return (
    <div className="grid gap-4">
      {cases.data && !organizationId ? (
        <KpiRow
          items={[
            { label: "Not resolved", value: cases.data.active },
            { label: "Assigned to you", value: cases.data.mine },
            {
              label: "Unassigned",
              value: cases.data.unassigned,
              footnote: cases.data.unassigned > 0 ? "Pick one up" : "Every case has an owner",
            },
          ]}
        />
      ) : null}
      <div className="flex flex-wrap items-end gap-3">
        <div className="w-40">
          <OptionSelect value={view} onValueChange={setView} options={viewOptions} />
        </div>
        <div className="w-36">
          <OptionSelect
            value={assignee}
            onValueChange={setAssignee}
            options={assigneeFilterOptions}
          />
        </div>
        <Input
          className="w-full sm:w-64"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder="Case number, subject, name or phone"
          aria-label="Search cases"
        />
        {canManage ? (
          <Button className="sm:ml-auto" onClick={() => setLogging(true)}>
            <Plus data-icon="inline-start" />
            Log a case
          </Button>
        ) : null}
      </div>
      {cases.isPending ? (
        <Skeleton className="h-40" />
      ) : cases.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{cases.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={cases.data.cases}
          pageSize={25}
          empty={
            <Empty className="border border-border bg-card">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <FolderOpen />
                </EmptyMedia>
                <EmptyTitle>{view === "active" ? "No open cases" : "No cases"}</EmptyTitle>
                <EmptyDescription>
                  Log a case when a payer or business reports a problem by phone, email or in
                  person.
                </EmptyDescription>
              </EmptyHeader>
              {canManage ? (
                <Button variant="outline" onClick={() => setLogging(true)}>
                  Log a case
                </Button>
              ) : null}
            </Empty>
          }
        />
      )}
      {canManage ? (
        <NewCaseDialog
          open={logging}
          onClose={() => setLogging(false)}
          organizationId={organizationId}
        />
      ) : null}
    </div>
  );
}

const emptyCase = {
  category: "payment_not_received" as Schemas["CaseCategory"],
  channel: "phone" as Schemas["CaseChannel"],
  priority: "normal" as Schemas["CasePriority"],
  subject: "",
  description: "",
  contact_name: "",
  contact_phone: "",
  contact_email: "",
  payment_reference: "",
};

function NewCaseDialog({
  open,
  onClose,
  organizationId,
}: {
  open: boolean;
  onClose: () => void;
  organizationId?: string;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const [form, setForm] = useState(emptyCase);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [failure, setFailure] = useState<string | null>(null);
  const set = (field: keyof typeof emptyCase) => (value: string) => {
    setForm((f) => ({ ...f, [field]: value }));
    setErrors((e) => ({ ...e, [field]: "" }));
  };
  const close = () => {
    setForm(emptyCase);
    setErrors({});
    setFailure(null);
    onClose();
  };
  const save = useMutation({
    mutationFn: async () => {
      const body: NewCase = {
        ...form,
        contact_phone: form.contact_phone || null,
        contact_email: form.contact_email || null,
        payment_reference: form.payment_reference || null,
        organization_id: organizationId ?? null,
      };
      const result = await browserApi.POST("/v1/admin/cases", { body });
      if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
      return result.data!.data.id;
    },
    onSuccess: async (id) => {
      toast.success("Case logged");
      await queryClient.invalidateQueries({ queryKey: ["admin", "cases"] });
      close();
      router.push(caseHref(id));
    },
    onError: (e) => {
      if (e instanceof ApiRequestError && e.details.length > 0)
        setErrors(Object.fromEntries(e.details.map((d) => [d.field, d.message])));
      else setFailure(e.message);
    },
  });
  const local = () => {
    const e: Record<string, string> = {};
    if (form.subject.trim().length < 3) e.subject = "Give the case a short subject";
    if (form.description.trim().length < 3) e.description = "Say what the person reported";
    if (!form.contact_name.trim()) e.contact_name = "Who reported it?";
    setErrors(e);
    return Object.keys(e).length === 0;
  };
  return (
    <Dialog open={open} onOpenChange={(o) => !o && close()}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Log a case</DialogTitle>
          <DialogDescription>
            A complaint or dispute from a payer, a business or anyone else. It is assigned to you;
            hand it on from the case page.
          </DialogDescription>
        </DialogHeader>
        <form
          noValidate
          className="grid gap-4"
          onSubmit={(e) => {
            e.preventDefault();
            setFailure(null);
            if (local()) save.mutate();
          }}
        >
          {failure ? (
            <Alert variant="destructive">
              <AlertDescription>{failure}</AlertDescription>
            </Alert>
          ) : null}
          <div className="grid gap-4 sm:grid-cols-2">
            <Field>
              <FieldLabel htmlFor="case-category">What it&apos;s about</FieldLabel>
              <OptionSelect
                id="case-category"
                value={form.category}
                onValueChange={set("category")}
                options={options(categoryLabel)}
              />
            </Field>
            <Field>
              <FieldLabel htmlFor="case-channel">How it reached us</FieldLabel>
              <OptionSelect
                id="case-channel"
                value={form.channel}
                onValueChange={set("channel")}
                options={options(channelLabel)}
              />
            </Field>
          </div>
          <Field data-invalid={Boolean(errors.subject) || undefined}>
            <FieldLabel htmlFor="case-subject">Subject</FieldLabel>
            <Input
              id="case-subject"
              maxLength={120}
              value={form.subject}
              onChange={(e) => set("subject")(e.target.value)}
              placeholder="e.g. Paid UGX 50,000, shop says nothing arrived"
              aria-invalid={Boolean(errors.subject) || undefined}
            />
            {errors.subject ? <FieldError>{errors.subject}</FieldError> : null}
          </Field>
          <Field data-invalid={Boolean(errors.description) || undefined}>
            <FieldLabel htmlFor="case-description">What they told you</FieldLabel>
            <Textarea
              id="case-description"
              rows={4}
              maxLength={4000}
              value={form.description}
              onChange={(e) => set("description")(e.target.value)}
              aria-invalid={Boolean(errors.description) || undefined}
            />
            {errors.description ? <FieldError>{errors.description}</FieldError> : null}
          </Field>
          <div className="grid gap-4 sm:grid-cols-2">
            <Field data-invalid={Boolean(errors.contact_name) || undefined}>
              <FieldLabel htmlFor="case-contact">Their name</FieldLabel>
              <Input
                id="case-contact"
                maxLength={120}
                value={form.contact_name}
                onChange={(e) => set("contact_name")(e.target.value)}
                aria-invalid={Boolean(errors.contact_name) || undefined}
              />
              {errors.contact_name ? <FieldError>{errors.contact_name}</FieldError> : null}
            </Field>
            <Field data-invalid={Boolean(errors.priority) || undefined}>
              <FieldLabel htmlFor="case-priority">Priority</FieldLabel>
              <OptionSelect
                id="case-priority"
                value={form.priority}
                onValueChange={set("priority")}
                options={options(priorityLabel)}
              />
            </Field>
            <Field data-invalid={Boolean(errors.contact_phone) || undefined}>
              <FieldLabel htmlFor="case-phone">Phone (optional)</FieldLabel>
              <Input
                id="case-phone"
                type="tel"
                value={form.contact_phone}
                onChange={(e) => set("contact_phone")(e.target.value)}
                placeholder="0772 123 456"
                aria-invalid={Boolean(errors.contact_phone) || undefined}
              />
              {errors.contact_phone ? <FieldError>{errors.contact_phone}</FieldError> : null}
            </Field>
            <Field data-invalid={Boolean(errors.contact_email) || undefined}>
              <FieldLabel htmlFor="case-email">Email (optional)</FieldLabel>
              <Input
                id="case-email"
                type="email"
                value={form.contact_email}
                onChange={(e) => set("contact_email")(e.target.value)}
                aria-invalid={Boolean(errors.contact_email) || undefined}
              />
              {errors.contact_email ? <FieldError>{errors.contact_email}</FieldError> : null}
            </Field>
          </div>
          <Field data-invalid={Boolean(errors.payment_reference) || undefined}>
            <FieldLabel htmlFor="case-payment">Payment (optional)</FieldLabel>
            <Input
              id="case-payment"
              className="font-mono"
              autoComplete="off"
              value={form.payment_reference}
              onChange={(e) => set("payment_reference")(e.target.value)}
              aria-invalid={Boolean(errors.payment_reference) || undefined}
            />
            {errors.payment_reference ? (
              <FieldError>{errors.payment_reference}</FieldError>
            ) : (
              <FieldDescription>
                Kivanta payment id or the MTN or Airtel transaction id. Links the case to the
                payment and its organisation.
              </FieldDescription>
            )}
          </Field>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={close}>
              Cancel
            </Button>
            <Button type="submit" disabled={save.isPending}>
              {save.isPending ? <Spinner data-icon="inline-start" /> : null}
              Log case
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/* ------------------------------------------------------------ case page */

export function CaseView({ caseId }: { caseId: string }) {
  const canManage = useStaff().can("platform.cases.manage");
  const queryClient = useQueryClient();
  const [paymentOpen, setPaymentOpen] = useState(false);
  const [resolving, setResolving] = useState(false);
  const [resolution, setResolution] = useState("");
  const detail = useQuery({
    queryKey: ["admin", "cases", "detail", caseId],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/cases/{case_id}", {
          params: { path: { case_id: caseId } },
        }),
      ),
  });
  const payment = useQuery({
    queryKey: ["admin", "payments", "detail", detail.data?.payment_id],
    enabled: paymentOpen && Boolean(detail.data?.payment_id),
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/payments/{payment_id}", {
          params: { path: { payment_id: detail.data!.payment_id! } },
        }),
      ),
  });
  const update = useMutation({
    mutationFn: async (body: Schemas["CaseUpdate"]) =>
      ensureOk(
        await browserApi.PATCH("/v1/admin/cases/{case_id}", {
          params: { path: { case_id: caseId } },
          body,
        }),
      ),
    onSuccess: async (_, body) => {
      toast.success(
        body.status === "resolved"
          ? "Case resolved"
          : body.status === "open" && detail.data?.status === "resolved"
            ? "Case reopened"
            : "Case updated",
      );
      setResolving(false);
      setResolution("");
      await queryClient.invalidateQueries({ queryKey: ["admin", "cases"] });
      await queryClient.invalidateQueries({ queryKey: ["admin", "work"] });
    },
    onError: (e) => toast.error(e.message),
  });

  if (detail.isPending) return <Skeleton className="h-96" />;
  if (detail.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{detail.error.message}</AlertDescription>
      </Alert>
    );
  const c: CaseDetail = detail.data;
  const resolved = c.status === "resolved";
  const workingStatuses = options(statusLabel).filter((o) => o.value !== "resolved");
  return (
    <div className="grid items-start gap-6 lg:grid-cols-[1fr_24rem]">
      <div className="grid gap-6">
        <Card>
          <CardHeader>
            <CardTitle>What was reported</CardTitle>
          </CardHeader>
          <CardContent className="grid gap-5">
            <p className="text-body whitespace-pre-wrap">{c.description}</p>
            <dl className="grid gap-x-8 gap-y-4 text-ui sm:grid-cols-2">
              <div>
                <dt className="text-caption text-muted-foreground">From</dt>
                <dd>{c.contact_name}</dd>
              </div>
              <div>
                <dt className="text-caption text-muted-foreground">Reached us by</dt>
                <dd>{channelLabel[c.channel]}</dd>
              </div>
              {c.contact_phone ? (
                <div>
                  <dt className="text-caption text-muted-foreground">Phone</dt>
                  <dd className="font-mono text-code">{c.contact_phone}</dd>
                </div>
              ) : null}
              {c.contact_email ? (
                <div>
                  <dt className="text-caption text-muted-foreground">Email</dt>
                  <dd>{c.contact_email}</dd>
                </div>
              ) : null}
              <div>
                <dt className="text-caption text-muted-foreground">Organisation</dt>
                <dd>
                  {c.organization_id && c.organization_name ? (
                    <Link
                      href={`/admin/organizations/${c.organization_id}` as Route}
                      className="hover:text-primary hover:underline"
                    >
                      {c.organization_name}
                    </Link>
                  ) : (
                    <span className="text-muted-foreground">Not linked</span>
                  )}
                </dd>
              </div>
              <div>
                <dt className="text-caption text-muted-foreground">Logged</dt>
                <dd>
                  {formatDateTimeEat(c.created_at)} by {c.created_by_name}
                </dd>
              </div>
            </dl>
          </CardContent>
        </Card>
        {c.payment ? (
          <Card>
            <CardHeader>
              <CardTitle>Payment</CardTitle>
              <CardAction>
                <Button variant="outline" size="sm" onClick={() => setPaymentOpen(true)}>
                  Status history
                </Button>
              </CardAction>
            </CardHeader>
            <CardContent className="grid gap-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <Amount value={c.payment.amount_minor} size="heading" />
                <TransactionStatusBadge
                  status={badgeStatus(c.payment.status as Schemas["Payment"]["status"])}
                />
              </div>
              <dl className="grid gap-x-8 gap-y-4 text-ui sm:grid-cols-2">
                <div>
                  <dt className="text-caption text-muted-foreground">Description</dt>
                  <dd>{c.payment.description}</dd>
                </div>
                <div>
                  <dt className="text-caption text-muted-foreground">Payer</dt>
                  <dd className="font-mono text-code">{c.payment.payer}</dd>
                </div>
                <div>
                  <dt className="text-caption text-muted-foreground">Network transaction id</dt>
                  <dd className="font-mono text-code break-all">
                    {c.payment.provider_reference ?? "—"}
                  </dd>
                </div>
                <div>
                  <dt className="text-caption text-muted-foreground">Environment</dt>
                  <dd>
                    <EnvironmentBadge environment={c.payment.environment} />
                  </dd>
                </div>
                <div>
                  <dt className="text-caption text-muted-foreground">Created</dt>
                  <dd>{formatDateTimeEat(c.payment.created_at)}</dd>
                </div>
                <div>
                  <dt className="text-caption text-muted-foreground">Refunded</dt>
                  <dd>
                    {c.payment.refunded_minor > 0 ? (
                      <Amount value={c.payment.refunded_minor} />
                    ) : (
                      <span className="text-muted-foreground">Nothing</span>
                    )}
                  </dd>
                </div>
              </dl>
              <p className="text-caption text-muted-foreground">
                Staff can&apos;t refund from here: a refund is the business&apos;s decision, made on
                its Transactions page. &quot;Check now&quot; on Control → Transactions asks the
                network again.
              </p>
            </CardContent>
          </Card>
        ) : null}
        {resolved ? (
          <Card>
            <CardHeader>
              <CardTitle>Resolution</CardTitle>
            </CardHeader>
            <CardContent className="grid gap-2">
              <p className="text-body whitespace-pre-wrap">{c.resolution}</p>
              <p className="text-caption text-muted-foreground">
                {c.resolved_by_name} · {formatDateTimeEat(c.resolved_at)}
              </p>
            </CardContent>
          </Card>
        ) : null}
      </div>
      <div className="grid gap-6">
        <Card>
          <CardHeader>
            <CardTitle>Case</CardTitle>
          </CardHeader>
          <CardContent className="grid gap-4">
            <Field>
              <FieldLabel htmlFor="case-status">Status</FieldLabel>
              {canManage && !resolved ? (
                <OptionSelect
                  id="case-status"
                  value={c.status}
                  onValueChange={(v) => update.mutate({ status: v as Schemas["CaseStatus"] })}
                  options={workingStatuses}
                  disabled={update.isPending}
                />
              ) : (
                <CaseStatusText status={c.status} />
              )}
            </Field>
            <Field>
              <FieldLabel htmlFor="case-priority-edit">Priority</FieldLabel>
              {canManage && !resolved ? (
                <OptionSelect
                  id="case-priority-edit"
                  value={c.priority}
                  onValueChange={(v) => update.mutate({ priority: v as Schemas["CasePriority"] })}
                  options={options(priorityLabel)}
                  disabled={update.isPending}
                />
              ) : (
                <PriorityText priority={c.priority} />
              )}
            </Field>
            <Field>
              <FieldLabel htmlFor="case-category-edit">Category</FieldLabel>
              {canManage && !resolved ? (
                <OptionSelect
                  id="case-category-edit"
                  value={c.category}
                  onValueChange={(v) => update.mutate({ category: v as Schemas["CaseCategory"] })}
                  options={options(categoryLabel)}
                  disabled={update.isPending}
                />
              ) : (
                <p className="text-ui">{categoryLabel[c.category]}</p>
              )}
            </Field>
            {canManage ? (
              resolved ? (
                <Button
                  variant="outline"
                  disabled={update.isPending}
                  onClick={() => update.mutate({ status: "open" })}
                >
                  Reopen case
                </Button>
              ) : (
                <Button onClick={() => setResolving(true)}>Resolve case</Button>
              )
            ) : null}
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>Work</CardTitle>
          </CardHeader>
          <CardContent>
            <WorkPanel target="case" id={c.id} />
          </CardContent>
        </Card>
      </div>
      <Dialog open={resolving} onOpenChange={(o) => !o && setResolving(false)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Resolve {c.reference}</DialogTitle>
            <DialogDescription>
              Say what you found and what was done. It is kept with the case and the case leaves
              everyone&apos;s My work list.
            </DialogDescription>
          </DialogHeader>
          <Field>
            <FieldLabel htmlFor="case-resolution">Resolution</FieldLabel>
            <Textarea
              id="case-resolution"
              rows={4}
              maxLength={2000}
              value={resolution}
              onChange={(e) => setResolution(e.target.value)}
              placeholder="e.g. MTN statement shows it paid on 18 Dec; the shop confirmed and served the customer."
            />
          </Field>
          <DialogFooter>
            <Button variant="outline" onClick={() => setResolving(false)}>
              Cancel
            </Button>
            <Button
              disabled={update.isPending || resolution.trim().length < 3}
              onClick={() => update.mutate({ status: "resolved", resolution })}
            >
              {update.isPending ? <Spinner data-icon="inline-start" /> : null}
              Resolve case
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <PaymentDetailSheet
        paymentId={paymentOpen ? (c.payment_id ?? null) : null}
        detail={payment.data}
        onClose={() => setPaymentOpen(false)}
      />
    </div>
  );
}

/* --------------------------------------------------------------- my work */

/** Unfinished items assigned to the signed-in staff member, for the overview. */
export function MyWork() {
  const work = useQuery({
    queryKey: ["admin", "work", "mine"],
    refetchInterval: 60_000,
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/work/mine")),
  });
  return (
    <Card>
      <CardHeader>
        <CardTitle>My work</CardTitle>
        <CardAction>
          <Link
            href={"/admin/cases" as Route}
            className="text-ui font-medium text-primary underline-offset-4 hover:underline"
          >
            All cases
          </Link>
        </CardAction>
      </CardHeader>
      <CardContent>
        {work.isPending ? (
          <Skeleton className="h-24" />
        ) : work.isError ? (
          <Alert variant="destructive">
            <AlertDescription>{work.error.message}</AlertDescription>
          </Alert>
        ) : work.data.length === 0 ? (
          <p className="text-ui text-muted-foreground">
            Nothing is assigned to you. Cases, verification reviews, risk flags and payouts under
            review can be assigned from their pages.
          </p>
        ) : (
          <ul className="grid divide-y divide-border">
            {work.data.map((item: MyWorkItem) => (
              <li
                key={`${item.target_type}-${item.target_id}`}
                className="grid gap-0.5 py-3 first:pt-0 last:pb-0"
              >
                <Link
                  href={item.path as Route}
                  className="text-ui font-medium hover:text-primary hover:underline"
                >
                  {item.title}
                </Link>
                <span className="text-caption text-muted-foreground">
                  {targetLabel[item.target_type]}
                  {item.organization_name ? ` · ${item.organization_name}` : ""} · assigned by{" "}
                  {item.assigned_by_name}, {formatRelativeDay(item.assigned_at)}
                </span>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}
