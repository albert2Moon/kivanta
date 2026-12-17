"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import {
  Badge,
  Button,
  Card,
  DialogContent,
  DialogRoot,
  EmptyState,
  ErrorState,
  Field,
  Input,
  PageHeader,
  Skeleton,
  TBody,
  TD,
  TestDataLabel,
  TH,
  THead,
  TR,
  Table,
  Textarea,
} from "@kivanta/ui";
import { FolderKanban, Plus } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";

import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { useCreateProject, useProjects } from "@/features/projects/queries";
import { formatDate } from "@/lib/format";
import { applyFieldErrors } from "@/lib/http";

export function ProjectsView() {
  const { organization } = useActiveMembership();
  const canManage = useCan("projects.manage");
  const projects = useProjects(organization.id);
  const [open, setOpen] = useState(false);

  const createButton = canManage ? (
    <Button onClick={() => setOpen(true)}>
      <Plus /> New project
    </Button>
  ) : null;

  return (
    <>
      <PageHeader
        title="Projects"
        label={<TestDataLabel />}
        description="Each project has independent credentials, webhooks, usage and transactions — one per product you integrate."
        actions={createButton}
      />
      <Card>
        {projects.isPending ? (
          <div className="grid gap-2 p-5">
            <Skeleton className="h-6" />
            <Skeleton className="h-6" />
          </div>
        ) : projects.isError ? (
          <ErrorState description={projects.error.message} onRetry={() => projects.refetch()} />
        ) : projects.data.length === 0 ? (
          <EmptyState
            icon={<FolderKanban />}
            title="No projects yet"
            description="Create a project to get API keys."
            action={createButton}
          />
        ) : (
          <Table>
            <THead>
              <tr>
                <TH>Name</TH>
                <TH>Slug</TH>
                <TH>Live access</TH>
                <TH>Status</TH>
                <TH>Created</TH>
              </tr>
            </THead>
            <TBody>
              {projects.data.map((p) => (
                <TR key={p.id}>
                  <TD>
                    <Link
                      href={`/dashboard/developer/projects/${p.id}` as Route}
                      className="font-medium text-foreground hover:text-primary"
                    >
                      {p.name}
                    </Link>
                    {p.description ? (
                      <p className="text-caption text-muted-foreground">{p.description}</p>
                    ) : null}
                  </TD>
                  <TD>
                    <code className="font-mono text-caption text-muted-foreground">{p.slug}</code>
                  </TD>
                  <TD>
                    {p.live_enabled_at ? <Badge>Enabled</Badge> : <Badge>Sandbox only</Badge>}
                  </TD>
                  <TD>
                    <Badge>{p.status}</Badge>
                  </TD>
                  <TD className="text-muted-foreground">{formatDate(p.created_at)}</TD>
                </TR>
              ))}
            </TBody>
          </Table>
        )}
      </Card>
      <CreateProjectDialog open={open} onOpenChange={setOpen} organizationId={organization.id} />
    </>
  );
}

const schema = z.object({
  name: z.string().trim().min(2, "Must be at least 2 characters").max(120),
  description: z.string().trim().max(500).optional(),
});

function CreateProjectDialog({
  open,
  onOpenChange,
  organizationId,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  organizationId: string;
}) {
  const create = useCreateProject(organizationId);
  const form = useForm<z.infer<typeof schema>>({
    resolver: zodResolver(schema),
    defaultValues: { name: "", description: "" },
  });
  const { errors } = form.formState;
  const onSubmit = form.handleSubmit(async (values) => {
    try {
      const project = await create.mutateAsync({
        name: values.name,
        description: values.description || undefined,
      });
      toast.success(`Project “${project.name}” created`);
      form.reset();
      onOpenChange(false);
    } catch (error) {
      if (!applyFieldErrors(error, form.setError))
        toast.error(error instanceof Error ? error.message : "Could not create the project.");
    }
  });
  return (
    <DialogRoot open={open} onOpenChange={onOpenChange}>
      <DialogContent
        title="New project"
        description="Projects start in sandbox. Live access requires a verified organization."
      >
        <form onSubmit={onSubmit} noValidate className="grid gap-4">
          <Field label="Name" htmlFor="project-name" error={errors.name?.message}>
            <Input
              id="project-name"
              autoFocus
              aria-invalid={!!errors.name}
              {...form.register("name")}
            />
          </Field>
          <Field
            label="Description"
            htmlFor="project-description"
            optional
            error={errors.description?.message}
          >
            <Textarea id="project-description" rows={2} {...form.register("description")} />
          </Field>
          <div className="mt-2 flex justify-end gap-2">
            <Button variant="outline" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" loading={create.isPending}>
              Create project
            </Button>
          </div>
        </form>
      </DialogContent>
    </DialogRoot>
  );
}
