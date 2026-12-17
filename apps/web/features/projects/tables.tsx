"use client";

import type { ApiKey, Project } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { FolderKanban, KeyRound } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";

import { DataTable } from "@/components/kivanta/data-table";
import { StateLabel } from "@/components/kivanta/status-text";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { EnvironmentBadge } from "@/features/organizations/status";
import { formatDate, formatDateTime } from "@/lib/format";

const projectHref = (id: string) => `/dashboard/developer/projects/${id}` as Route;

const projectColumns: ColumnDef<Project, unknown>[] = [
  {
    accessorKey: "name",
    header: "Name",
    cell: ({ row }) => (
      <div className="min-w-0">
        <Link
          href={projectHref(row.original.id)}
          className="font-medium hover:text-primary hover:underline"
        >
          {row.original.name}
        </Link>
        {row.original.description ? (
          <p className="truncate text-caption text-muted-foreground">{row.original.description}</p>
        ) : null}
      </div>
    ),
  },
  {
    accessorKey: "slug",
    header: "Slug",
    cell: ({ row }) => (
      <code className="font-mono text-code text-muted-foreground">{row.original.slug}</code>
    ),
  },
  {
    id: "live",
    accessorFn: (p) => (p.live_enabled_at ? "Live enabled" : "Sandbox only"),
    header: "Live access",
    cell: ({ getValue }) => <Badge variant="outline">{getValue() as string}</Badge>,
  },
  {
    accessorKey: "status",
    header: "Status",
    cell: ({ row }) => <StateLabel state={row.original.status} />,
  },
  {
    accessorKey: "created_at",
    header: "Created",
    cell: ({ row }) => (
      <span className="text-muted-foreground">{formatDate(row.original.created_at)}</span>
    ),
  },
];

export function ProjectsTable({
  projects,
  createAction,
}: {
  projects: Project[];
  createAction?: React.ReactNode;
}) {
  return (
    <DataTable
      columns={projectColumns}
      data={projects}
      filterPlaceholder={projects.length > 10 ? "Search projects" : undefined}
      empty={
        <Empty className="border border-border">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <FolderKanban />
            </EmptyMedia>
            <EmptyTitle>No projects yet</EmptyTitle>
            <EmptyDescription>Create a project to get its own test keys.</EmptyDescription>
          </EmptyHeader>
          {createAction ? <EmptyContent>{createAction}</EmptyContent> : null}
        </Empty>
      }
    />
  );
}

type KeyRow = ApiKey & { project: { id: string; name: string; status: string } };

const allKeyColumns: ColumnDef<KeyRow, unknown>[] = [
  {
    accessorKey: "name",
    header: "Name",
    cell: ({ row }) => <span className="font-medium">{row.original.name}</span>,
  },
  {
    id: "project",
    accessorFn: (k) => k.project.name,
    header: "Project",
    cell: ({ row }) => (
      <Link
        href={projectHref(row.original.project.id)}
        className="hover:text-primary hover:underline"
      >
        {row.original.project.name}
      </Link>
    ),
  },
  {
    accessorKey: "key_prefix",
    header: "Key",
    cell: ({ row }) => <code className="font-mono text-code">{row.original.key_prefix}…</code>,
  },
  {
    accessorKey: "environment",
    header: "Environment",
    cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
  },
  {
    accessorKey: "last_used_at",
    header: "Last used",
    cell: ({ row }) => (
      <span className="text-muted-foreground">
        {row.original.last_used_at ? formatDateTime(row.original.last_used_at) : "Never"}
      </span>
    ),
  },
  {
    id: "status",
    // Keys of an archived project don't authenticate until it is restored.
    accessorFn: (k) =>
      k.revoked_at ? "revoked" : k.project.status === "archived" ? "paused" : "active",
    header: "Status",
    cell: ({ getValue }) => (
      <span title={getValue() === "paused" ? "The project is archived" : undefined}>
        <StateLabel state={getValue() as string} />
      </span>
    ),
  },
];

export function AllApiKeysTable({ keys }: { keys: KeyRow[] }) {
  return (
    <DataTable
      columns={allKeyColumns}
      data={keys}
      filterPlaceholder="Search keys"
      empty={
        <Empty className="border border-border">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <KeyRound />
            </EmptyMedia>
            <EmptyTitle>No API keys yet</EmptyTitle>
            <EmptyDescription>
              Keys belong to a project. Open a project to create its first test key.
            </EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button render={<Link href="/dashboard/developer/projects" />} nativeButton={false}>
              Go to projects
            </Button>
          </EmptyContent>
        </Empty>
      }
    />
  );
}
