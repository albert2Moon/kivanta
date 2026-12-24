"use client";

import { type Schemas, type User, unwrap } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import type { Route } from "next";
import { Search } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { DataTable } from "@/components/kivanta/data-table";
import { OptionSelect } from "@/components/kivanta/option-select";
import { StateLabel } from "@/components/kivanta/status-text";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { VerificationBadge } from "@/features/organizations/status";
import { browserApi } from "@/lib/api/browser";
import { displayEmail, formatDate, formatDateTime } from "@/lib/format";
import { useCursorPages } from "@/lib/use-cursor-pages";
import { useDebounced } from "@/lib/use-debounced";

type OrgRow = Schemas["OrganizationAdminView"];

const userColumns: ColumnDef<User, unknown>[] = [
  {
    accessorKey: "full_name",
    header: "Name",
    cell: ({ row }) => (
      <Link
        href={`/admin/users/${row.original.id}` as Route}
        className="font-medium hover:text-primary hover:underline"
      >
        {row.original.full_name}
      </Link>
    ),
  },
  {
    accessorKey: "email",
    header: "Email",
    cell: ({ row }) => (
      <span className="text-muted-foreground">{displayEmail(row.original.email)}</span>
    ),
  },
  {
    accessorKey: "status",
    header: "Status",
    cell: ({ row }) => <StateLabel state={row.original.status} />,
  },
  {
    id: "email_verified",
    accessorFn: (u) => (u.email_verified_at ? "Yes" : "No"),
    header: "Email verified",
  },
  {
    accessorKey: "last_login_at",
    header: "Last sign-in",
    cell: ({ row }) => (
      <span className="text-muted-foreground">{formatDateTime(row.original.last_login_at)}</span>
    ),
  },
  {
    accessorKey: "created_at",
    header: "Joined",
    cell: ({ row }) => (
      <span className="text-muted-foreground">{formatDate(row.original.created_at)}</span>
    ),
  },
];

/** Control's users, paged and searched on the server so every account can be found. */
export function AdminUsersTable() {
  const [search, setSearch] = useState("");
  const [status, setStatus] = useState("all");
  const q = useDebounced(search.trim(), 300);
  const users = useCursorPages<User>({
    queryKey: ["admin", "users"],
    filters: [q, status],
    fetchPage: async ({ before, limit }) =>
      unwrap(
        await browserApi.GET("/v1/admin/users", {
          params: {
            query: {
              search: q || undefined,
              status: status === "all" ? undefined : (status as User["status"]),
              before,
              limit,
            },
          },
        }),
      ),
  });
  return (
    <ListShell
      search={search}
      onSearch={setSearch}
      placeholder="Name, email or user ID"
      filters={
        <div className="w-44">
          <OptionSelect
            value={status}
            onValueChange={setStatus}
            options={[
              { value: "all", label: "All statuses" },
              { value: "active", label: "Active" },
              { value: "suspended", label: "Suspended" },
              { value: "disabled", label: "Disabled or closed" },
            ]}
          />
        </div>
      }
      query={users}
    >
      <DataTable
        columns={userColumns}
        data={users.rows}
        server={users.paging}
        empty={<NoMatches what="users" />}
      />
    </ListShell>
  );
}

const orgColumns: ColumnDef<OrgRow, unknown>[] = [
  {
    id: "name",
    accessorFn: (r) => r.organization.name,
    header: "Name",
    cell: ({ row }) => (
      <Link
        href={`/admin/organizations/${row.original.organization.id}` as Route}
        className="font-medium hover:text-primary hover:underline"
      >
        {row.original.organization.name}
      </Link>
    ),
  },
  {
    id: "kind",
    accessorFn: (r) => (r.organization.kind === "business" ? "Business" : "Developer"),
    header: "Type",
  },
  { id: "country", accessorFn: (r) => r.organization.country_code, header: "Country" },
  {
    id: "status",
    accessorFn: (r) => (r.closed_at ? "closed" : r.organization.status),
    header: "Status",
    cell: ({ row }) => (
      <StateLabel state={row.original.closed_at ? "closed" : row.original.organization.status} />
    ),
  },
  {
    id: "verification",
    accessorFn: (r) => r.organization.verification_status,
    header: "Verification",
    cell: ({ row }) => <VerificationBadge status={row.original.organization.verification_status} />,
  },
  { accessorKey: "member_count", header: "Members", meta: { numeric: true } },
  { accessorKey: "project_count", header: "Projects", meta: { numeric: true } },
  {
    id: "created",
    accessorFn: (r) => r.organization.created_at,
    header: "Created",
    cell: ({ row }) => (
      <span className="text-muted-foreground">
        {formatDate(row.original.organization.created_at)}
      </span>
    ),
  },
];

/** Control's organisations (closed ones too), paged and searched on the server. */
export function AdminOrganizationsTable() {
  const [search, setSearch] = useState("");
  const [status, setStatus] = useState("all");
  const [kind, setKind] = useState("all");
  const q = useDebounced(search.trim(), 300);
  const orgs = useCursorPages<OrgRow>({
    queryKey: ["admin", "organizations"],
    filters: [q, status, kind],
    cursorOf: (r) => r.organization.created_at,
    fetchPage: async ({ before, limit }) =>
      unwrap(
        await browserApi.GET("/v1/admin/organizations", {
          params: {
            query: {
              search: q || undefined,
              status: status === "all" ? undefined : (status as "active" | "suspended" | "closed"),
              kind: kind === "all" ? undefined : (kind as "business" | "developer"),
              before,
              limit,
            },
          },
        }),
      ),
  });
  return (
    <ListShell
      search={search}
      onSearch={setSearch}
      placeholder="Name, owner email or organisation ID"
      filters={
        <>
          <div className="w-44">
            <OptionSelect
              value={status}
              onValueChange={setStatus}
              options={[
                { value: "all", label: "All statuses" },
                { value: "active", label: "Active" },
                { value: "suspended", label: "Suspended" },
                { value: "closed", label: "Closed" },
              ]}
            />
          </div>
          <div className="w-44">
            <OptionSelect
              value={kind}
              onValueChange={setKind}
              options={[
                { value: "all", label: "All types" },
                { value: "business", label: "Business" },
                { value: "developer", label: "Developer" },
              ]}
            />
          </div>
        </>
      }
      query={orgs}
    >
      <DataTable
        columns={orgColumns}
        data={orgs.rows}
        server={orgs.paging}
        empty={<NoMatches what="organisations" />}
      />
    </ListShell>
  );
}

function ListShell({
  search,
  onSearch,
  placeholder,
  filters,
  query,
  children,
}: {
  search: string;
  onSearch: (value: string) => void;
  placeholder: string;
  filters: React.ReactNode;
  query: { isPending: boolean; isError: boolean; error: Error };
  children: React.ReactNode;
}) {
  return (
    <div className="grid gap-4">
      <div className="flex flex-wrap gap-3">
        <div className="relative w-full sm:w-80">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input
            className="pl-8"
            aria-label="Search"
            placeholder={placeholder}
            value={search}
            onChange={(e) => onSearch(e.target.value)}
          />
        </div>
        {filters}
      </div>
      {query.isPending ? (
        <Skeleton className="h-64" />
      ) : query.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{query.error.message}</AlertDescription>
        </Alert>
      ) : (
        children
      )}
    </div>
  );
}

function NoMatches({ what }: { what: string }) {
  return (
    <Empty className="border border-border bg-card">
      <EmptyHeader>
        <EmptyTitle>No {what} found</EmptyTitle>
        <EmptyDescription>Try another search or clear the filters.</EmptyDescription>
      </EmptyHeader>
    </Empty>
  );
}
