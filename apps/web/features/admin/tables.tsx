"use client";

import type { Schemas, User } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import type { Route } from "next";
import Link from "next/link";

import { DataTable } from "@/components/kivanta/data-table";
import { StateLabel } from "@/components/kivanta/status-text";
import { VerificationBadge } from "@/features/organizations/status";
import { displayEmail, formatDate, formatDateTime } from "@/lib/format";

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

export function AdminUsersTable({ users }: { users: User[] }) {
  return (
    <DataTable columns={userColumns} data={users} filterPlaceholder="Search users" pageSize={20} />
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
    // Searching "closed" finds organisations their owners closed.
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

export function AdminOrganizationsTable({ organizations }: { organizations: OrgRow[] }) {
  return (
    <DataTable
      columns={orgColumns}
      data={organizations}
      filterPlaceholder="Search organisations"
      pageSize={20}
    />
  );
}
