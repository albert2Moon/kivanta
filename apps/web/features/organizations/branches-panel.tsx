"use client";

import { type Branch, type BranchStatus, ApiRequestError, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { ColumnDef } from "@tanstack/react-table";
import { MapPin, MoreHorizontal, Plus } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { StateLabel } from "@/components/kivanta/status-text";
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
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { browserApi } from "@/lib/api/browser";
import { formatDate } from "@/lib/format";

const branchKeys = (orgId: string) => ["organizations", orgId, "branches"] as const;

function useBranches(orgId: string) {
  return useQuery({
    queryKey: branchKeys(orgId),
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/branches", {
          params: { path: { organization_id: orgId } },
        }),
      ),
  });
}

type BranchValues = { name: string; location: string; phone: string };

function useBranchMutations(orgId: string) {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: branchKeys(orgId) });
  const body = (v: BranchValues) => ({
    name: v.name.trim(),
    location: v.location.trim(),
    phone: v.phone.trim() || null,
  });
  return {
    create: useMutation({
      mutationFn: async (v: BranchValues) =>
        unwrap(
          await browserApi.POST("/v1/organizations/{organization_id}/branches", {
            params: { path: { organization_id: orgId } },
            body: body(v),
          }),
        ),
      onSuccess: refresh,
    }),
    update: useMutation({
      mutationFn: async ({ id, values }: { id: string; values: BranchValues }) =>
        unwrap(
          await browserApi.PATCH("/v1/organizations/{organization_id}/branches/{branch_id}", {
            params: { path: { organization_id: orgId, branch_id: id } },
            body: body(values),
          }),
        ),
      onSuccess: refresh,
    }),
    setStatus: useMutation({
      mutationFn: async ({ id, status }: { id: string; status: BranchStatus }) =>
        unwrap(
          await browserApi.POST("/v1/organizations/{organization_id}/branches/{branch_id}/status", {
            params: { path: { organization_id: orgId, branch_id: id } },
            body: { status },
          }),
        ),
      onSuccess: refresh,
    }),
  };
}

/** Branches (shops, outlets) of a business. */
export function BranchesPanel() {
  const { organization } = useActiveMembership();
  const canManage = useCan("organization.update");
  const branches = useBranches(organization.id);
  const mutations = useBranchMutations(organization.id);
  const [show, setShow] = useState<BranchStatus>("active");
  const [editing, setEditing] = useState<Branch | "new" | null>(null);

  const columns = useMemo<ColumnDef<Branch, unknown>[]>(
    () => [
      {
        accessorKey: "name",
        header: "Name",
        cell: ({ row }) => <span className="font-medium">{row.original.name}</span>,
      },
      { accessorKey: "location", header: "Location" },
      {
        accessorKey: "phone",
        header: "Phone",
        cell: ({ row }) =>
          row.original.phone ? (
            <span className="font-mono text-code">{row.original.phone}</span>
          ) : (
            <span className="text-muted-foreground">—</span>
          ),
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <StateLabel state={row.original.status} />,
      },
      {
        accessorKey: "created_at",
        header: "Added",
        cell: ({ row }) => (
          <span className="text-muted-foreground">{formatDate(row.original.created_at)}</span>
        ),
      },
      {
        id: "actions",
        enableSorting: false,
        header: () => <span className="sr-only">Actions</span>,
        cell: ({ row }) => {
          const b = row.original;
          if (!canManage) return null;
          const archived = b.status === "archived";
          const change = async () => {
            try {
              await mutations.setStatus.mutateAsync({
                id: b.id,
                status: archived ? "active" : "archived",
              });
              toast.success(archived ? `${b.name} restored` : `${b.name} archived`);
            } catch (error) {
              toast.error(error instanceof Error ? error.message : "The branch couldn't change.");
            }
          };
          return (
            <div className="text-right">
              <DropdownMenu>
                <DropdownMenuTrigger
                  render={
                    <Button variant="ghost" size="icon-sm" aria-label={`Actions for ${b.name}`} />
                  }
                >
                  <MoreHorizontal />
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  {archived ? null : (
                    <DropdownMenuItem onClick={() => setEditing(b)}>Edit</DropdownMenuItem>
                  )}
                  <DropdownMenuItem onClick={change}>
                    {archived ? "Restore" : "Archive"}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
          );
        },
      },
    ],
    [canManage, mutations.setStatus],
  );

  if (branches.isPending) return <Skeleton className="h-40" />;
  if (branches.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{branches.error.message}</AlertDescription>
      </Alert>
    );

  const all = branches.data;
  const archivedCount = all.filter((b) => b.status === "archived").length;
  const rows = all.filter((b) => b.status === show);
  const addButton = canManage ? (
    <Button onClick={() => setEditing("new")}>
      <Plus data-icon="inline-start" /> Add branch
    </Button>
  ) : null;

  return (
    <section className="grid gap-3">
      {all.length === 0 ? (
        <Empty className="border border-border">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <MapPin />
            </EmptyMedia>
            <EmptyTitle>No branches yet</EmptyTitle>
            <EmptyDescription>
              Add each shop or outlet where you take payments. Each branch will get its own payment
              QR code and reports when payments launch.
            </EmptyDescription>
          </EmptyHeader>
          {addButton ? <EmptyContent>{addButton}</EmptyContent> : null}
        </Empty>
      ) : (
        <>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <Tabs value={show} onValueChange={(v) => setShow(v as BranchStatus)}>
              <TabsList>
                <TabsTrigger value="active">Active ({all.length - archivedCount})</TabsTrigger>
                <TabsTrigger value="archived">Archived ({archivedCount})</TabsTrigger>
              </TabsList>
            </Tabs>
            {addButton}
          </div>
          <DataTable
            columns={columns}
            data={rows}
            density="comfortable"
            filterPlaceholder={rows.length > 10 ? "Search branches" : undefined}
          />
        </>
      )}
      <BranchDialog branch={editing} onClose={() => setEditing(null)} mutations={mutations} />
    </section>
  );
}

function BranchDialog({
  branch,
  onClose,
  mutations,
}: {
  branch: Branch | "new" | null;
  onClose: () => void;
  mutations: ReturnType<typeof useBranchMutations>;
}) {
  const isNew = branch === "new";
  const existing = branch && branch !== "new" ? branch : null;
  return (
    <Dialog open={branch !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{isNew ? "Add a branch" : `Edit ${existing?.name ?? "branch"}`}</DialogTitle>
          <DialogDescription>
            A branch is a shop, outlet or office where your business takes payments.
          </DialogDescription>
        </DialogHeader>
        {branch !== null ? (
          // Keyed so the form resets whenever a different branch is opened.
          <BranchForm
            key={existing?.id ?? "new"}
            initial={{
              name: existing?.name ?? "",
              location: existing?.location ?? "",
              phone: existing?.phone ?? "",
            }}
            pending={mutations.create.isPending || mutations.update.isPending}
            onCancel={onClose}
            onSubmit={async (values) => {
              if (existing) await mutations.update.mutateAsync({ id: existing.id, values });
              else await mutations.create.mutateAsync(values);
              toast.success(existing ? "Branch updated" : `${values.name.trim()} added`);
              onClose();
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}

function BranchForm({
  initial,
  pending,
  onCancel,
  onSubmit,
}: {
  initial: BranchValues;
  pending: boolean;
  onCancel: () => void;
  onSubmit: (values: BranchValues) => Promise<void>;
}) {
  const [values, setValues] = useState(initial);
  const [errors, setErrors] = useState<Partial<Record<keyof BranchValues, string>>>({});
  const [error, setError] = useState<string | null>(null);
  const set = (k: keyof BranchValues) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setValues((prev) => ({ ...prev, [k]: e.target.value }));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    const next: typeof errors = {};
    if (values.name.trim().length < 2) next.name = "Enter a name of at least 2 characters.";
    if (values.location.trim().length < 2) next.location = "Enter where this branch is.";
    setErrors(next);
    if (Object.keys(next).length) return;
    try {
      await onSubmit(values);
    } catch (err) {
      if (err instanceof ApiRequestError && err.details.length) {
        setErrors(
          Object.fromEntries(err.details.map((d) => [d.field, d.message])) as typeof errors,
        );
      } else {
        setError(err instanceof Error ? err.message : "The branch couldn't be saved.");
      }
    }
  };

  const field = (
    k: keyof BranchValues,
    label: string,
    props: React.ComponentProps<typeof Input> = {},
    description?: string,
  ) => (
    <Field data-invalid={errors[k] ? true : undefined}>
      <FieldLabel htmlFor={`branch-${k}`}>{label}</FieldLabel>
      <Input
        id={`branch-${k}`}
        value={values[k]}
        onChange={set(k)}
        aria-invalid={errors[k] ? true : undefined}
        {...props}
      />
      {description ? <FieldDescription>{description}</FieldDescription> : null}
      {errors[k] ? <FieldError>{errors[k]}</FieldError> : null}
    </Field>
  );

  return (
    <form onSubmit={submit} noValidate>
      <FieldGroup>
        {error ? (
          <Alert variant="destructive">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        {field(
          "name",
          "Name",
          { autoFocus: true, autoComplete: "off" },
          "For example, Kikuubo shop.",
        )}
        {field(
          "location",
          "Location",
          { autoComplete: "street-address" },
          "Street, area and town.",
        )}
        {field("phone", "Phone (optional)", { type: "tel", autoComplete: "tel" })}
      </FieldGroup>
      <DialogFooter className="mt-6">
        <Button variant="outline" type="button" onClick={onCancel}>
          Cancel
        </Button>
        <Button type="submit" disabled={pending}>
          {pending ? <Spinner data-icon="inline-start" /> : null}
          Save branch
        </Button>
      </DialogFooter>
    </form>
  );
}
