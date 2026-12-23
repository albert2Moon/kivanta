"use client";

import { ApiRequestError, type Schemas, unwrap } from "@kivanta/api-client";
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { ColumnDef } from "@tanstack/react-table";
import { RotateCcw, UserCog } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable, type ServerPaging } from "@/components/kivanta/data-table";
import { OptionSelect } from "@/components/kivanta/option-select";
import { StatusText } from "@/components/kivanta/status-text";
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
import { Badge } from "@/components/ui/badge";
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
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { browserApi } from "@/lib/api/browser";
import { formatDate, formatDateTimeEat, roleLabel, targetLabel } from "@/lib/format";

type ProjectRow = Schemas["ProjectAdminView"];
type StaffRow = Schemas["StaffMember"];
type DeadEvent = Schemas["DeadEvent"];
type AuditEntry = Schemas["AuditSearchEntry"];

async function ensureOk(result: { error?: unknown; response: Response }) {
  if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
}

/* ----------------------------------------------------------------- Projects */

export function ProjectsControl({
  organizationId,
  canManage,
}: {
  organizationId?: string;
  canManage: boolean;
}) {
  const queryClient = useQueryClient();
  const key = ["admin", "projects", organizationId ?? "all"];
  const projects = useQuery({
    queryKey: key,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/projects", {
          params: { query: { organization_id: organizationId } },
        }),
      ),
  });
  const [pending, setPending] = useState<{ project: ProjectRow; enabled: boolean } | null>(null);
  const toggle = useMutation({
    mutationFn: async ({ id, enabled }: { id: string; enabled: boolean }) =>
      unwrap(
        await browserApi.POST("/v1/admin/projects/{project_id}/live-access", {
          params: { path: { project_id: id } },
          body: { enabled },
        }),
      ),
    onSuccess: (p, v) => {
      toast.success(
        v.enabled ? `Live access approved for ${p.name}` : `Live access revoked for ${p.name}`,
      );
      queryClient.invalidateQueries({ queryKey: ["admin", "projects"] });
    },
    onError: (e) => toast.error(e.message),
  });

  const columns = useMemo<ColumnDef<ProjectRow, unknown>[]>(
    () => [
      {
        accessorKey: "name",
        header: "Project",
        cell: ({ row }) => <span className="font-medium">{row.original.name}</span>,
      },
      ...(organizationId
        ? []
        : [
            {
              accessorKey: "organization_name",
              header: "Organisation",
              cell: ({ row }: { row: { original: ProjectRow } }) => (
                <Link
                  href={`/admin/organizations/${row.original.organization_id}` as Route}
                  className="hover:text-primary hover:underline"
                >
                  {row.original.organization_name}
                </Link>
              ),
            } satisfies ColumnDef<ProjectRow, unknown>,
          ]),
      {
        accessorKey: "organization_verification_status",
        header: "Organisation",
        cell: ({ row }) =>
          row.original.organization_verification_status === "verified"
            ? "Verified"
            : "Not verified",
      },
      {
        id: "live",
        accessorFn: (p) => (p.live_enabled_at ? "on" : "off"),
        header: "Live access",
        cell: ({ row }) =>
          row.original.live_enabled_at ? (
            <StatusText tone="on">Since {formatDate(row.original.live_enabled_at)}</StatusText>
          ) : (
            <StatusText tone="off">Not approved</StatusText>
          ),
      },
      { accessorKey: "sandbox_keys", header: "Test keys", meta: { numeric: true } },
      { accessorKey: "live_keys", header: "Live keys", meta: { numeric: true } },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) => {
          if (!canManage) return null;
          const p = row.original;
          const eligible = p.organization_verification_status === "verified";
          return (
            <div className="text-right">
              {p.live_enabled_at ? (
                <Button
                  size="sm"
                  variant="ghost"
                  className="text-destructive"
                  onClick={() => setPending({ project: p, enabled: false })}
                >
                  Revoke live
                </Button>
              ) : (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={!eligible}
                  title={eligible ? undefined : "The organisation must be verified first"}
                  onClick={() => setPending({ project: p, enabled: true })}
                >
                  Approve live
                </Button>
              )}
            </div>
          );
        },
      },
    ],
    [organizationId, canManage],
  );

  if (projects.isPending) return <Skeleton className="h-32" />;
  if (projects.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{projects.error.message}</AlertDescription>
      </Alert>
    );
  return (
    <>
      <DataTable
        columns={columns}
        data={projects.data}
        filterPlaceholder={projects.data.length > 10 ? "Search projects" : undefined}
        pageSize={20}
        empty={
          <Empty className="border border-border bg-card">
            <EmptyHeader>
              <EmptyTitle>No projects</EmptyTitle>
            </EmptyHeader>
          </Empty>
        }
      />
      <AlertDialog open={pending !== null} onOpenChange={(o) => !o && setPending(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              {pending?.enabled
                ? `Approve live access for ${pending.project.name}?`
                : `Revoke live access for ${pending?.project.name}?`}
            </AlertDialogTitle>
            <AlertDialogDescription>
              {pending?.enabled
                ? "The organisation can then create live keys for this project. Live payments still depend on provider integrations."
                : "The project's live keys stop working immediately. Test keys are not affected."}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant={pending?.enabled ? "default" : "destructive"}
              onClick={() => {
                if (pending) toggle.mutate({ id: pending.project.id, enabled: pending.enabled });
                setPending(null);
              }}
            >
              {pending?.enabled ? "Approve live access" : "Revoke live access"}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

/* -------------------------------------------------------------------- Staff */

const staffRoles = [
  {
    value: "platform_support",
    label: "Support",
    description: "Read-only access to Control: organisations, users and the queue.",
  },
  {
    value: "platform_super_admin",
    label: "Super admin",
    description: "Full access, including decisions, suspensions and staff roles.",
  },
];

export function StaffControl({
  currentUserId,
  canManage,
}: {
  currentUserId: string;
  canManage: boolean;
}) {
  const queryClient = useQueryClient();
  const staff = useQuery({
    queryKey: ["admin", "staff"],
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/staff")),
  });
  const [grantOpen, setGrantOpen] = useState(false);
  const [removing, setRemoving] = useState<StaffRow | null>(null);
  const [phoneFor, setPhoneFor] = useState<StaffRow | null>(null);
  const refresh = () => queryClient.invalidateQueries({ queryKey: ["admin", "staff"] });
  const invitations = useQuery({
    queryKey: ["admin", "staff", "invitations"],
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/staff/invitations")),
  });
  const resend = useMutation({
    mutationFn: async (id: string) =>
      unwrap(
        await browserApi.POST("/v1/admin/staff/invitations/{invitation_id}/resend", {
          params: { path: { invitation_id: id } },
        }),
      ),
    onSuccess: (i) => {
      toast.success(`Sent again to ${i.email}; the earlier link no longer works`);
      refresh();
    },
    onError: (e) => toast.error(e.message),
  });
  const cancelInvite = useMutation({
    mutationFn: async (id: string) =>
      ensureOk(
        await browserApi.DELETE("/v1/admin/staff/invitations/{invitation_id}", {
          params: { path: { invitation_id: id } },
        }),
      ),
    onSuccess: () => {
      toast.success("Invitation cancelled");
      refresh();
    },
    onError: (e) => toast.error(e.message),
  });
  const revoke = useMutation({
    mutationFn: async (row: StaffRow) =>
      ensureOk(
        await browserApi.DELETE("/v1/admin/staff/{user_id}/{role}", {
          params: { path: { user_id: row.user_id, role: row.role as "platform_support" } },
        }),
      ),
    onSuccess: () => {
      toast.success("Role removed");
      refresh();
    },
    onError: (e) => toast.error(e.message),
  });

  const columns = useMemo<ColumnDef<StaffRow, unknown>[]>(
    () => [
      {
        accessorKey: "full_name",
        header: "Name",
        cell: ({ row }) => (
          <Link
            href={`/admin/users/${row.original.user_id}` as Route}
            className="font-medium hover:text-primary hover:underline"
          >
            {row.original.full_name}
          </Link>
        ),
      },
      {
        accessorKey: "email",
        header: "Email",
        cell: ({ row }) => <span className="text-muted-foreground">{row.original.email}</span>,
      },
      { accessorKey: "role", header: "Role", cell: ({ row }) => roleLabel(row.original.role) },
      {
        accessorKey: "granted_by_name",
        header: "Granted by",
        cell: ({ row }) => row.original.granted_by_name ?? "Command line",
      },
      {
        accessorKey: "alert_phone",
        header: "Alert SMS",
        enableSorting: false,
        cell: ({ row }) => {
          if (row.original.role !== "platform_super_admin") {
            return <span className="text-muted-foreground">—</span>;
          }
          const phone = row.original.alert_phone;
          return (
            <div className="flex items-center gap-2">
              <span className={phone ? "tabular-nums" : "text-muted-foreground"}>
                {phone ? `+${phone}` : "Email only"}
              </span>
              {canManage ? (
                <Button size="sm" variant="ghost" onClick={() => setPhoneFor(row.original)}>
                  {phone ? "Change" : "Add phone"}
                </Button>
              ) : null}
            </div>
          );
        },
      },
      {
        accessorKey: "granted_at",
        header: "Since",
        cell: ({ row }) => (
          <span className="text-muted-foreground">{formatDate(row.original.granted_at)}</span>
        ),
      },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) =>
          canManage && row.original.user_id !== currentUserId ? (
            <div className="text-right">
              <Button
                size="sm"
                variant="ghost"
                className="text-destructive"
                onClick={() => setRemoving(row.original)}
              >
                Remove role
              </Button>
            </div>
          ) : null,
      },
    ],
    [canManage, currentUserId],
  );

  return (
    <div className="grid gap-4">
      {canManage ? (
        <div className="flex justify-end">
          <Button onClick={() => setGrantOpen(true)}>
            <UserCog data-icon="inline-start" /> Invite staff member
          </Button>
        </div>
      ) : null}
      {staff.isPending ? (
        <Skeleton className="h-32" />
      ) : staff.isError ? null : (
        <DataTable columns={columns} data={staff.data} />
      )}
      {invitations.data && invitations.data.length > 0 ? (
        <section className="grid gap-3">
          <h2 className="text-heading">Invitations</h2>
          <ul className="grid divide-y divide-border rounded-lg border border-border">
            {invitations.data.map((i) => (
              <li key={i.id} className="flex flex-wrap items-center gap-x-4 gap-y-2 p-4">
                <div className="grid min-w-0 flex-1 gap-0.5">
                  <span className="font-medium break-all">{i.email}</span>
                  <span className="text-caption text-muted-foreground">
                    {roleLabel(i.role)} · invited by {i.invited_by_name} ·{" "}
                    {i.state === "expired"
                      ? "expired"
                      : i.sent_at
                        ? `valid until ${formatDate(i.expires_at)}`
                        : "sending…"}
                  </span>
                </div>
                <StatusText tone="off">{i.state === "expired" ? "Expired" : "Waiting"}</StatusText>
                {canManage ? (
                  <div className="flex gap-2">
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={resend.isPending}
                      onClick={() => resend.mutate(i.id)}
                    >
                      Resend
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      className="text-destructive"
                      disabled={cancelInvite.isPending}
                      onClick={() => cancelInvite.mutate(i.id)}
                    >
                      Cancel
                    </Button>
                  </div>
                ) : null}
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      <GrantStaffDialog open={grantOpen} onOpenChange={setGrantOpen} onDone={refresh} />
      <AlertPhoneDialog member={phoneFor} onClose={() => setPhoneFor(null)} onDone={refresh} />
      <AlertDialog open={removing !== null} onOpenChange={(o) => !o && setRemoving(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              Remove {removing ? roleLabel(removing.role) : ""} from {removing?.full_name}?
            </AlertDialogTitle>
            <AlertDialogDescription>
              They lose access to Control the next time they load a page.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              onClick={() => {
                if (removing) revoke.mutate(removing);
                setRemoving(null);
              }}
            >
              Remove role
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

function AlertPhoneDialog({
  member,
  onClose,
  onDone,
}: {
  member: StaffRow | null;
  onClose: () => void;
  onDone: () => void;
}) {
  const [phone, setPhone] = useState("");
  const save = useMutation({
    mutationFn: async (value: string | null) =>
      unwrap(
        await browserApi.PUT("/v1/admin/staff/{user_id}/alert-phone", {
          params: { path: { user_id: member?.user_id ?? "" } },
          body: { phone: value },
        }),
      ),
    onSuccess: (_, value) => {
      toast.success(value ? "Alert phone saved" : "SMS alerts turned off");
      onClose();
      onDone();
    },
  });
  return (
    <Dialog
      open={member !== null}
      onOpenChange={(o) => {
        if (o) return;
        save.reset();
        setPhone("");
        onClose();
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>SMS alerts for {member?.full_name}</DialogTitle>
          <DialogDescription>
            Live alerts (a failed reconciliation, or a payout or refund under review) are texted to
            this number as well as emailed. Test-mode alerts are emailed only. Texts are sent
            through Kivanta&apos;s live Africa&apos;s Talking account.
          </DialogDescription>
        </DialogHeader>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            save.mutate(phone.trim());
          }}
        >
          <FieldGroup>
            {save.isError ? (
              <Alert variant="destructive">
                <AlertDescription>{save.error.message}</AlertDescription>
              </Alert>
            ) : null}
            <Field>
              <FieldLabel htmlFor="alert-phone">Phone</FieldLabel>
              <Input
                id="alert-phone"
                type="tel"
                inputMode="tel"
                placeholder={member?.alert_phone ? `+${member.alert_phone}` : "0772 123 456"}
                value={phone}
                onChange={(e) => setPhone(e.target.value)}
                autoFocus
              />
              <FieldDescription>A Ugandan mobile number.</FieldDescription>
            </Field>
          </FieldGroup>
          <DialogFooter className="mt-6">
            {member?.alert_phone ? (
              <Button
                variant="outline"
                type="button"
                className="text-destructive sm:mr-auto"
                disabled={save.isPending}
                onClick={() => save.mutate(null)}
              >
                Turn off SMS
              </Button>
            ) : null}
            <Button variant="outline" type="button" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={!phone.trim() || save.isPending}>
              {save.isPending ? <Spinner data-icon="inline-start" /> : null}
              Save phone
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function GrantStaffDialog({
  open,
  onOpenChange,
  onDone,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onDone: () => void;
}) {
  const [email, setEmail] = useState("");
  const [role, setRole] = useState("platform_support");
  const grant = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/admin/staff/invitations", {
          body: { email: email.trim(), role: role as "platform_support" },
        }),
      ),
    onSuccess: () => {
      toast.success(`Invitation sent to ${email.trim()}`);
      setEmail("");
      onOpenChange(false);
      onDone();
    },
  });
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Invite a staff member</DialogTitle>
          <DialogDescription>
            They get an email with a link to choose their name and password, then set up two-factor
            sign-in. The link works once, for 7 days. Someone who already has a Kivanta account
            signs in with it and accepts.
          </DialogDescription>
        </DialogHeader>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            grant.mutate();
          }}
        >
          <FieldGroup>
            {grant.isError ? (
              <Alert variant="destructive">
                <AlertDescription>{grant.error.message}</AlertDescription>
              </Alert>
            ) : null}
            <Field>
              <FieldLabel htmlFor="staff-email">Email</FieldLabel>
              <Input
                id="staff-email"
                type="email"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                autoFocus
              />
            </Field>
            <Field>
              <FieldLabel htmlFor="staff-role">Role</FieldLabel>
              <OptionSelect
                id="staff-role"
                value={role}
                onValueChange={setRole}
                options={staffRoles}
              />
              <FieldDescription>
                {staffRoles.find((r) => r.value === role)?.description}
              </FieldDescription>
            </Field>
          </FieldGroup>
          <DialogFooter className="mt-6">
            <Button variant="outline" type="button" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={!email.trim() || grant.isPending}>
              {grant.isPending ? <Spinner data-icon="inline-start" /> : null}
              Send invitation
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/* --------------------------------------------------------------- Failed jobs */

export function FailedJobs() {
  const queryClient = useQueryClient();
  const jobs = useQuery({
    queryKey: ["admin", "dead-events"],
    queryFn: async () => unwrap(await browserApi.GET("/v1/admin/system/dead-events")),
  });
  const retry = useMutation({
    mutationFn: async (id: string) =>
      ensureOk(
        await browserApi.POST("/v1/admin/system/dead-events/{event_id}/retry", {
          params: { path: { event_id: id } },
        }),
      ),
    onSuccess: () => {
      toast.success("Job queued again");
      queryClient.invalidateQueries({ queryKey: ["admin", "dead-events"] });
    },
    onError: (e) => toast.error(e.message),
  });
  const columns = useMemo<ColumnDef<DeadEvent, unknown>[]>(
    () => [
      {
        accessorKey: "topic",
        header: "Job",
        cell: ({ row }) => <code className="font-mono text-code">{row.original.topic}</code>,
      },
      {
        accessorKey: "last_error",
        header: "Last error",
        cell: ({ row }) => (
          <span className="line-clamp-2 max-w-md text-muted-foreground">
            {row.original.last_error ?? "—"}
          </span>
        ),
      },
      { accessorKey: "attempts", header: "Attempts", meta: { numeric: true } },
      {
        accessorKey: "created_at",
        header: "Created",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.created_at)}
          </span>
        ),
      },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) => (
          <div className="text-right">
            <Button
              size="sm"
              variant="outline"
              disabled={retry.isPending}
              onClick={() => retry.mutate(row.original.id)}
            >
              <RotateCcw data-icon="inline-start" /> Retry
            </Button>
          </div>
        ),
      },
    ],
    [retry],
  );
  if (jobs.isPending) return <Skeleton className="h-24" />;
  if (jobs.isError) return null;
  return (
    <DataTable
      columns={columns}
      data={jobs.data}
      empty={
        <Empty className="border border-border bg-card">
          <EmptyHeader>
            <EmptyTitle>No failed jobs</EmptyTitle>
            <EmptyDescription>
              Every background job has been delivered or is still being retried.
            </EmptyDescription>
          </EmptyHeader>
        </Empty>
      }
    />
  );
}

/* ----------------------------------------------------------------- Audit log */

const actionFilters = [
  { value: "", label: "All actions" },
  { value: "user.", label: "Accounts and sign-ins" },
  { value: "organization.", label: "Organisations" },
  { value: "member.", label: "Members and invitations" },
  { value: "verification.", label: "Verification" },
  { value: "project.", label: "Projects" },
  { value: "api_key.", label: "API keys" },
  { value: "payment.", label: "Payments" },
  { value: "refund.", label: "Refunds" },
  { value: "payout", label: "Payouts and payout numbers" },
  { value: "invoice.", label: "Invoices" },
  { value: "billing.", label: "Kivanta billing" },
  { value: "risk_flag.", label: "Risk" },
  { value: "case.", label: "Cases" },
  { value: "work.", label: "Assignments and staff notes" },
  { value: "provider_credentials.", label: "Provider credentials" },
  { value: "webhook_", label: "Webhooks" },
  { value: "platform.", label: "Staff roles" },
  { value: "staff.", label: "Staff invitations" },
  { value: "system.", label: "System" },
];

/** `refund.approved` → "Refund approved"; the code stays visible underneath. */
function actionText(action: string): string {
  const text = action.replace(/[._]/g, " ").trim();
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** Control page for an audit target, where one exists. */
function targetHref(type: string, id: string, organizationId?: string | null): Route | null {
  switch (type) {
    case "organization":
      return `/admin/organizations/${id}` as Route;
    case "user":
      return `/admin/users/${id}` as Route;
    case "verification":
      return `/admin/verification/${id}` as Route;
    case "case":
      return `/admin/cases/${id}` as Route;
    case "project":
      return `/admin/projects` as Route;
    case "risk_flag":
      return "/admin/risk" as Route;
    case "payout":
    case "refund":
    case "payout_account":
      return "/admin/payouts" as Route;
    case "billing_invoice":
      return "/admin/billing" as Route;
    case "webhook_delivery":
    case "webhook_endpoint":
      return "/admin/webhooks" as Route;
    case "payment":
      return "/admin/transactions" as Route;
    case "message_template":
      return "/admin/message-templates" as Route;
    case "staff_invitation":
      return "/admin/staff" as Route;
    case "reconciliation_run":
      return "/admin/reconciliation" as Route;
    default:
      return organizationId ? (`/admin/organizations/${organizationId}` as Route) : null;
  }
}

const targetColumn: ColumnDef<AuditEntry, unknown> = {
  id: "target",
  accessorFn: (e) => e.target_type ?? "",
  header: "Target",
  cell: ({ row }) => {
    const { target_type: type, target_id: id, organization_id } = row.original;
    if (!type) return <span className="text-muted-foreground">—</span>;
    const href = id ? targetHref(type, id, organization_id) : null;
    const label = targetLabel(type);
    return (
      <span className="grid">
        {href ? (
          <Link href={href} className="hover:text-primary hover:underline">
            {label}
          </Link>
        ) : (
          <span>{label}</span>
        )}
        {id ? (
          <span className="font-mono text-caption text-muted-foreground" title={id}>
            {id.slice(0, 8)}
          </span>
        ) : null}
      </span>
    );
  },
};

const organizationColumn: ColumnDef<AuditEntry, unknown> = {
  id: "organization",
  accessorFn: (e) => e.organization_name ?? "",
  header: "Organisation",
  cell: ({ row }) =>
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
};

export function AuditLogView({ organizationId }: { organizationId?: string }) {
  const [action, setAction] = useState("");
  const [page, setPage] = useState({ action, index: 0, size: 50 });
  // A new filter starts from the newest page.
  if (page.action !== action) setPage({ action, index: 0, size: page.size });
  const log = useInfiniteQuery({
    queryKey: ["admin", "audit", action, organizationId ?? "", page.size],
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }) =>
      unwrap(
        await browserApi.GET("/v1/admin/audit-logs", {
          params: {
            query: {
              action: action || undefined,
              organization_id: organizationId,
              before: pageParam,
              limit: page.size,
            },
          },
        }),
      ),
    getNextPageParam: (page) => page.next_before ?? undefined,
  });
  const pages = log.data?.pages ?? [];
  const entries = pages[page.index]?.entries ?? [];
  const hasNextPage = page.index + 1 < pages.length || Boolean(log.hasNextPage);
  const paging: ServerPaging = {
    pageIndex: page.index,
    pageSize: page.size,
    hasNextPage,
    isFetching: log.isFetchingNextPage,
    onFirst: () => setPage((p) => ({ ...p, index: 0 })),
    onPrevious: () => setPage((p) => ({ ...p, index: Math.max(0, p.index - 1) })),
    onNext: async () => {
      if (page.index + 1 >= pages.length) await log.fetchNextPage();
      setPage((p) => ({ ...p, index: p.index + 1 }));
    },
    onPageSizeChange: (size) => setPage((p) => ({ ...p, index: 0, size })),
  };
  const columns = useMemo<ColumnDef<AuditEntry, unknown>[]>(
    () => [
      {
        accessorKey: "occurred_at",
        header: "Time (EAT)",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.occurred_at).replace(" EAT", "")}
          </span>
        ),
      },
      {
        accessorKey: "action",
        header: "Action",
        cell: ({ row }) => (
          <span className="grid">
            <span>{actionText(row.original.action)}</span>
            <code className="font-mono text-caption text-muted-foreground">
              {row.original.action}
            </code>
          </span>
        ),
      },
      targetColumn,
      {
        id: "actor",
        accessorFn: (e) => e.actor_name ?? e.actor_type,
        header: "By",
        cell: ({ row }) =>
          row.original.actor_id && row.original.actor_name ? (
            <Link
              href={`/admin/users/${row.original.actor_id}` as Route}
              className="hover:text-primary hover:underline"
            >
              {row.original.actor_name}
            </Link>
          ) : (
            <span className="text-muted-foreground">{roleLabel(row.original.actor_type)}</span>
          ),
      },
      ...(organizationId ? [] : [organizationColumn]),
      {
        accessorKey: "ip_address",
        header: "IP",
        cell: ({ row }) => (
          <span className="amount text-muted-foreground">{row.original.ip_address ?? "—"}</span>
        ),
      },
    ],
    [organizationId],
  );
  return (
    <div className="grid gap-4">
      <div className="w-64">
        <OptionSelect
          value={action}
          onValueChange={setAction}
          options={actionFilters}
          placeholder="All actions"
        />
      </div>
      {log.isPending ? (
        <Skeleton className="h-64" />
      ) : log.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{log.error.message}</AlertDescription>
        </Alert>
      ) : (
        <>
          <DataTable
            columns={columns}
            data={entries}
            server={paging}
            empty={
              <Empty className="border border-border bg-card">
                <EmptyHeader>
                  <EmptyMedia variant="icon">
                    <RotateCcw />
                  </EmptyMedia>
                  <EmptyTitle>No matching entries</EmptyTitle>
                </EmptyHeader>
              </Empty>
            }
          />
        </>
      )}
      <Badge variant="outline" className="sr-only">
        {entries.length} entries
      </Badge>
    </div>
  );
}
