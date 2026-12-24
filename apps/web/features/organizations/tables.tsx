"use client";

import type { AuditLogEntry, Member } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { ScrollText, Users } from "lucide-react";

import { DataTable, type Density } from "@/components/kivanta/data-table";
import { StateLabel, StatusText } from "@/components/kivanta/status-text";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { formatDate, formatDateTime, roleLabel, targetLabel, displayEmail } from "@/lib/format";

const memberColumns: ColumnDef<Member, unknown>[] = [
  {
    accessorKey: "full_name",
    header: "Name",
    cell: ({ row }) => <span className="font-medium">{row.original.full_name}</span>,
  },
  {
    accessorKey: "email",
    header: "Email",
    cell: ({ row }) => (
      <span className="text-muted-foreground">{displayEmail(row.original.email)}</span>
    ),
  },
  { accessorKey: "role", header: "Role", cell: ({ row }) => roleLabel(row.original.role) },
  {
    accessorKey: "mfa_enabled",
    header: "Two-factor",
    cell: ({ row }) => (
      <StatusText tone={row.original.mfa_enabled ? "on" : "off"}>
        {row.original.mfa_enabled ? "On" : "Off"}
      </StatusText>
    ),
  },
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
];

export function MembersTable({
  members,
  density = "compact",
}: {
  members: Member[];
  density?: Density;
}) {
  return (
    <DataTable
      columns={memberColumns}
      data={members}
      density={density}
      filterPlaceholder={members.length > 10 ? "Search members" : undefined}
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
  );
}

const auditColumns: ColumnDef<AuditLogEntry, unknown>[] = [
  {
    accessorKey: "occurred_at",
    header: "Time",
    cell: ({ row }) => (
      <span className="whitespace-nowrap text-muted-foreground">
        {formatDateTime(row.original.occurred_at)}
      </span>
    ),
  },
  {
    accessorKey: "action",
    header: "Action",
    cell: ({ row }) => <code className="font-mono text-code">{row.original.action}</code>,
  },
  {
    accessorKey: "actor_type",
    header: "Actor",
    cell: ({ row }) => (
      <span className="text-muted-foreground">{roleLabel(row.original.actor_type)}</span>
    ),
  },
  {
    accessorKey: "target_type",
    header: "Target",
    cell: ({ row }) => (
      <span className="text-muted-foreground">
        {row.original.target_type ? targetLabel(row.original.target_type) : "—"}
      </span>
    ),
  },
];

export function AuditTable({
  entries,
  density = "compact",
}: {
  entries: AuditLogEntry[];
  density?: Density;
}) {
  return (
    <DataTable
      columns={auditColumns}
      data={entries}
      density={density}
      filterPlaceholder="Search actions"
      empty={
        <Empty className="border border-border">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <ScrollText />
            </EmptyMedia>
            <EmptyTitle>No audit entries yet</EmptyTitle>
            <EmptyDescription>Security-relevant actions will be listed here.</EmptyDescription>
          </EmptyHeader>
        </Empty>
      }
    />
  );
}
