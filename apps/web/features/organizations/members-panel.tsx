"use client";

import type { AssignableRole, Invitation, Member } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { Mail, MoreHorizontal, UserPlus, Users } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable, type Density } from "@/components/kivanta/data-table";
import { OptionSelect } from "@/components/kivanta/option-select";
import { StateLabel, StatusText } from "@/components/kivanta/status-text";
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
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Empty, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import {
  useInvitations,
  useMembers,
  useTeamMutations,
} from "@/features/organizations/team-queries";
import { formatDate, roleLabel } from "@/lib/format";

/** Roles that can be given by invitation or role change (never Owner). */
export const assignableRoles: { value: AssignableRole; label: string; description: string }[] = [
  {
    value: "org_admin",
    label: "Admin",
    description: "Everything except billing changes, including managing members.",
  },
  { value: "org_developer", label: "Developer", description: "Projects, API keys and webhooks." },
  {
    value: "org_finance",
    label: "Finance",
    description: "Payments, billing, credits and the audit log.",
  },
  { value: "org_viewer", label: "Viewer", description: "Can see everything, change nothing." },
];

export function MembersPanel({
  currentUserId,
  density = "compact",
}: {
  currentUserId: string;
  density?: Density;
}) {
  const { organization } = useActiveMembership();
  const canManage = useCan("members.manage");
  const members = useMembers(organization.id);
  const invitations = useInvitations(organization.id);
  const mutations = useTeamMutations(organization.id);
  const [inviteOpen, setInviteOpen] = useState(false);
  const [changing, setChanging] = useState<Member | null>(null);
  const [removing, setRemoving] = useState<Member | null>(null);
  const noun = organization.kind === "business" ? "business" : "organisation";

  const memberColumns = useMemo<ColumnDef<Member, unknown>[]>(
    () => [
      {
        accessorKey: "full_name",
        header: "Name",
        cell: ({ row }) => <span className="font-medium">{row.original.full_name}</span>,
      },
      {
        accessorKey: "email",
        header: "Email",
        cell: ({ row }) => <span className="text-muted-foreground">{row.original.email}</span>,
      },
      { accessorKey: "role", header: "Role", cell: ({ row }) => roleLabel(row.original.role) },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <StateLabel state={row.original.status} />,
      },
      {
        accessorKey: "joined_at",
        header: "Joined",
        cell: ({ row }) => (
          <span className="text-muted-foreground">{formatDate(row.original.joined_at)}</span>
        ),
      },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) => {
          const m = row.original;
          // The API enforces these rules too; this only hides actions it would refuse.
          if (!canManage || m.user_id === currentUserId || m.role === "org_owner") return null;
          return (
            <div className="text-right">
              <DropdownMenu>
                <DropdownMenuTrigger
                  render={
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label={`Actions for ${m.full_name}`}
                    />
                  }
                >
                  <MoreHorizontal />
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem onClick={() => setChanging(m)}>Change role</DropdownMenuItem>
                  <DropdownMenuSeparator />
                  <DropdownMenuItem variant="destructive" onClick={() => setRemoving(m)}>
                    Remove from {noun}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
          );
        },
      },
    ],
    [canManage, currentUserId, noun],
  );

  const invitationColumns = useMemo<ColumnDef<Invitation, unknown>[]>(
    () => [
      {
        accessorKey: "email",
        header: "Email",
        cell: ({ row }) => <span className="font-medium">{row.original.email}</span>,
      },
      { accessorKey: "role", header: "Role", cell: ({ row }) => roleLabel(row.original.role) },
      { accessorKey: "invited_by_name", header: "Invited by" },
      {
        accessorKey: "state",
        header: "Status",
        cell: ({ row }) =>
          row.original.state === "expired" ? (
            <StatusText tone="off">Expired</StatusText>
          ) : (
            <StatusText tone="on">{row.original.sent_at ? "Sent" : "Sending"}</StatusText>
          ),
      },
      {
        accessorKey: "expires_at",
        header: "Expires",
        cell: ({ row }) => (
          <span className="text-muted-foreground">{formatDate(row.original.expires_at)}</span>
        ),
      },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) =>
          canManage ? (
            <div className="flex justify-end gap-1">
              <Button
                variant="ghost"
                size="sm"
                disabled={mutations.resend.isPending}
                onClick={async () => {
                  try {
                    await mutations.resend.mutateAsync(row.original.id);
                    toast.success(`Invitation sent again to ${row.original.email}`);
                  } catch (error) {
                    toast.error(
                      error instanceof Error ? error.message : "The invitation couldn't be resent.",
                    );
                  }
                }}
              >
                Resend
              </Button>
              <Button
                variant="ghost"
                size="sm"
                className="text-destructive"
                disabled={mutations.revoke.isPending}
                onClick={async () => {
                  try {
                    await mutations.revoke.mutateAsync(row.original.id);
                    toast.success("Invitation revoked");
                  } catch (error) {
                    toast.error(
                      error instanceof Error
                        ? error.message
                        : "The invitation couldn't be revoked.",
                    );
                  }
                }}
              >
                Revoke
              </Button>
            </div>
          ) : null,
      },
    ],
    [canManage, mutations.resend, mutations.revoke],
  );

  return (
    <div className="grid gap-8">
      <section className="grid gap-3">
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div>
            <h2 className="text-heading">Members</h2>
            <p className="text-ui text-muted-foreground">
              People who can sign in to this {noun}, and what they can do.
            </p>
          </div>
          {canManage ? (
            <Button onClick={() => setInviteOpen(true)}>
              <UserPlus data-icon="inline-start" /> Invite member
            </Button>
          ) : null}
        </div>
        {members.isPending ? (
          <Skeleton className="h-24" />
        ) : members.isError ? (
          <Alert variant="destructive">
            <AlertDescription>{members.error.message}</AlertDescription>
          </Alert>
        ) : (
          <DataTable
            columns={memberColumns}
            data={members.data}
            density={density}
            filterPlaceholder={members.data.length > 10 ? "Search members" : undefined}
            empty={
              <Empty className="border border-border">
                <EmptyHeader>
                  <EmptyMedia variant="icon">
                    <Users />
                  </EmptyMedia>
                  <EmptyTitle>No members</EmptyTitle>
                </EmptyHeader>
              </Empty>
            }
          />
        )}
      </section>

      {invitations.data && invitations.data.length > 0 ? (
        <section className="grid gap-3">
          <div>
            <h2 className="text-heading">Pending invitations</h2>
            <p className="text-ui text-muted-foreground">
              Invitations work for 7 days. Resending sends a new link and the old one stops working.
            </p>
          </div>
          <DataTable columns={invitationColumns} data={invitations.data} density={density} />
        </section>
      ) : null}

      <InviteDialog open={inviteOpen} onOpenChange={setInviteOpen} noun={noun} />
      <ChangeRoleDialog member={changing} onClose={() => setChanging(null)} />
      <AlertDialog open={removing !== null} onOpenChange={(o) => !o && setRemoving(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Remove {removing?.full_name}?</AlertDialogTitle>
            <AlertDialogDescription>
              They lose access to this {noun} immediately. You can invite them again later.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={mutations.remove.isPending}
              onClick={async () => {
                if (!removing) return;
                try {
                  await mutations.remove.mutateAsync(removing.user_id);
                  toast.success(`${removing.full_name} was removed`);
                } catch (error) {
                  toast.error(
                    error instanceof Error ? error.message : "The member couldn't be removed.",
                  );
                }
                setRemoving(null);
              }}
            >
              Remove member
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

function RoleField({
  id,
  value,
  onChange,
}: {
  id: string;
  value: AssignableRole;
  onChange: (role: AssignableRole) => void;
}) {
  const selected = assignableRoles.find((r) => r.value === value);
  return (
    <Field>
      <FieldLabel htmlFor={id}>Role</FieldLabel>
      <OptionSelect
        id={id}
        value={value}
        onValueChange={(v) => onChange(v as AssignableRole)}
        options={assignableRoles}
      />
      {selected ? <FieldDescription>{selected.description}</FieldDescription> : null}
    </Field>
  );
}

function InviteDialog({
  open,
  onOpenChange,
  noun,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  noun: string;
}) {
  const { organization } = useActiveMembership();
  const { invite } = useTeamMutations(organization.id);
  const [email, setEmail] = useState("");
  const [role, setRole] = useState<AssignableRole>("org_viewer");
  const [error, setError] = useState<string | null>(null);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!/^\S+@\S+\.\S+$/.test(email.trim())) return setError("Enter a valid email address.");
    try {
      await invite.mutateAsync({ email: email.trim(), role });
      toast.success(`Invitation sent to ${email.trim()}`);
      setEmail("");
      onOpenChange(false);
    } catch (err) {
      setError(err instanceof Error ? err.message : "The invitation couldn't be sent.");
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Invite a member</DialogTitle>
          <DialogDescription>
            We&apos;ll email them a link to join this {noun}. It works for 7 days.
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
              <FieldLabel htmlFor="invite-email">Email</FieldLabel>
              <Input
                id="invite-email"
                type="email"
                autoComplete="off"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                autoFocus
              />
            </Field>
            <RoleField id="invite-role" value={role} onChange={setRole} />
          </FieldGroup>
          <DialogFooter className="mt-6">
            <Button variant="outline" type="button" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={invite.isPending}>
              {invite.isPending ? (
                <Spinner data-icon="inline-start" />
              ) : (
                <Mail data-icon="inline-start" />
              )}
              Send invitation
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function ChangeRoleDialog({ member, onClose }: { member: Member | null; onClose: () => void }) {
  const { organization } = useActiveMembership();
  const { changeRole } = useTeamMutations(organization.id);
  const [role, setRole] = useState<AssignableRole | null>(null);
  const current = (member?.role as AssignableRole | undefined) ?? "org_viewer";
  const value = role ?? current;

  const save = async () => {
    if (!member) return;
    try {
      await changeRole.mutateAsync({ userId: member.user_id, role: value });
      toast.success(`${member.full_name} is now ${roleLabel(value)}`);
      setRole(null);
      onClose();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "The role couldn't be changed.");
    }
  };

  return (
    <Dialog
      open={member !== null}
      onOpenChange={(o) => {
        if (!o) {
          setRole(null);
          onClose();
        }
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Change role for {member?.full_name}</DialogTitle>
          <DialogDescription>The change applies the next time they load a page.</DialogDescription>
        </DialogHeader>
        <RoleField id="change-role" value={value} onChange={setRole} />
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={save} disabled={changeRole.isPending || value === current}>
            {changeRole.isPending ? <Spinner data-icon="inline-start" /> : null}
            Save role
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
