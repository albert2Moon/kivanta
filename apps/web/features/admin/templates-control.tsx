"use client";

import type { ControlMessageTemplate } from "@kivanta/api-client";
import { unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { ColumnDef } from "@tanstack/react-table";
import { Eye, Pencil, Plus, Trash2 } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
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
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { MessagePreviewPanel } from "@/features/notifications/message-preview";
import { TemplateDialog } from "@/features/notifications/templates-card";
import type { TemplateInput } from "@/features/notifications/queries";
import { browserApi } from "@/lib/api/browser";
import { formatDateTimeEat } from "@/lib/format";

const KEY = ["admin", "message-templates"];

function useControlTemplates(q: string) {
  return useQuery({
    queryKey: [...KEY, q],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/message-templates", {
          params: { query: { q: q || undefined } },
        }),
      ),
  });
}

/** Every organisation's templates; staff can correct or remove them. */
export function TemplatesControl() {
  const queryClient = useQueryClient();
  const [q, setQ] = useState("");
  const [search, setSearch] = useState("");
  const templates = useControlTemplates(search);
  const [editing, setEditing] = useState<ControlMessageTemplate | "new" | null>(null);
  const [viewing, setViewing] = useState<ControlMessageTemplate | null>(null);
  const [deleting, setDeleting] = useState<ControlMessageTemplate | null>(null);
  const refresh = () => queryClient.invalidateQueries({ queryKey: KEY });
  const save = useMutation({
    mutationFn: async ({ id, body }: { id?: string; body: TemplateInput }) =>
      id
        ? unwrap(
            await browserApi.PUT("/v1/admin/message-templates/{template_id}", {
              params: { path: { template_id: id } },
              body,
            }),
          )
        : unwrap(await browserApi.POST("/v1/admin/message-templates", { body })),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: async (id: string) => {
      const res = await browserApi.DELETE("/v1/admin/message-templates/{template_id}", {
        params: { path: { template_id: id } },
      });
      if (res.error) unwrap(res);
    },
    onSuccess: refresh,
  });

  const columns = useMemo<ColumnDef<ControlMessageTemplate, unknown>[]>(
    () => [
      {
        accessorKey: "organization_name",
        header: "Owner",
        cell: ({ row }) =>
          row.original.organization_id ? (
            <Link
              className="underline"
              href={`/admin/organizations/${row.original.organization_id}` as Route}
            >
              {row.original.organization_name}
            </Link>
          ) : (
            <span className="font-medium">Kivanta default</span>
          ),
      },
      { accessorKey: "name", header: "Template" },
      {
        accessorKey: "channel",
        header: "Channel",
        cell: ({ row }) => (row.original.channel === "sms" ? "SMS" : "Email"),
      },
      {
        accessorKey: "body",
        header: "Text",
        cell: ({ row }) => (
          <span className="line-clamp-2 max-w-md text-caption text-muted-foreground">
            {row.original.subject ? `${row.original.subject} — ` : ""}
            {row.original.body}
          </span>
        ),
      },
      {
        accessorKey: "updated_at",
        header: "Changed",
        cell: ({ row }) => formatDateTimeEat(row.original.updated_at),
      },
      {
        id: "actions",
        header: "",
        cell: ({ row }) => (
          <div className="flex justify-end gap-1">
            <Button
              variant="ghost"
              size="icon"
              aria-label={`Preview ${row.original.name}`}
              onClick={() => setViewing(row.original)}
            >
              <Eye />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label={`Edit ${row.original.name}`}
              onClick={() => setEditing(row.original)}
            >
              <Pencil />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label={`Delete ${row.original.name}`}
              onClick={() => setDeleting(row.original)}
            >
              <Trash2 />
            </Button>
          </div>
        ),
      },
    ],
    [],
  );

  return (
    <div className="grid gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <form
          className="flex max-w-md flex-1 gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            setSearch(q.trim());
          }}
        >
          <Input
            aria-label="Search templates"
            placeholder="Template or organisation name"
            value={q}
            onChange={(e) => setQ(e.target.value)}
          />
          <Button type="submit" variant="outline">
            Search
          </Button>
        </form>
        <Button onClick={() => setEditing("new")}>
          <Plus data-icon="inline-start" /> New Kivanta template
        </Button>
      </div>
      {templates.isPending ? (
        <Skeleton className="h-32" />
      ) : templates.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{templates.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={templates.data}
          empty={
            <Empty className="border border-border">
              <EmptyHeader>
                <EmptyTitle>No templates</EmptyTitle>
                <EmptyDescription>
                  {search ? "Nothing matches this search." : "No organisation has saved one yet."}
                </EmptyDescription>
              </EmptyHeader>
            </Empty>
          }
        />
      )}
      {editing ? (
        <TemplateDialog
          scope="control"
          template={editing === "new" ? null : editing}
          title={editing === "new" ? "New Kivanta template" : undefined}
          pending={save.isPending}
          description={
            editing === "new"
              ? "Every organisation can use it; they can't change it."
              : editing.organization_id
                ? `${editing.organization_name}'s template. Your change is recorded in the audit log.`
                : "A Kivanta default, used by every organisation. Your change is recorded in the audit log."
          }
          onSave={(body) =>
            save.mutateAsync({ id: editing === "new" ? undefined : editing.id, body })
          }
          onClose={() => setEditing(null)}
        />
      ) : null}
      {viewing ? (
        <Dialog open onOpenChange={(o) => !o && setViewing(null)}>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>{viewing.name}</DialogTitle>
              <DialogDescription>
                With example values; the business appears as &ldquo;Your business&rdquo;.
              </DialogDescription>
            </DialogHeader>
            <MessagePreviewPanel scope="control" request={{ template_id: viewing.id }} />
          </DialogContent>
        </Dialog>
      ) : null}
      <AlertDialog open={deleting !== null} onOpenChange={(o) => !o && setDeleting(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete this template?</AlertDialogTitle>
            <AlertDialogDescription>
              {deleting?.organization_name ?? "No organisation"} can no longer use “{deleting?.name}
              ”. Messages already sent are not changed. Recorded in the audit log.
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
    </div>
  );
}
