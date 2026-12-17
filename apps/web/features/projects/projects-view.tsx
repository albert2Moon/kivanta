"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Plus } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { toast } from "sonner";
import { z } from "zod";

import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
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
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "@/components/ui/empty";
import { Field, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { Textarea } from "@/components/ui/textarea";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { ProjectsTable } from "@/features/projects/tables";
import { useCreateProject, useProjects } from "@/features/projects/queries";
import { applyFieldErrors } from "@/lib/http";

export function ProjectsView() {
  const { organization } = useActiveMembership();
  const canManage = useCan("projects.manage");
  const projects = useProjects(organization.id);
  const [open, setOpen] = useState(false);

  const createButton = canManage ? (
    <Button onClick={() => setOpen(true)}>
      <Plus data-icon="inline-start" /> New project
    </Button>
  ) : null;

  return (
    <>
      <PageHeader
        title="Projects"
        label={<TestDataLabel />}
        description="One project per product you integrate. Each has its own keys, settings and records."
        actions={projects.data && projects.data.length > 0 ? createButton : null}
      />
      {projects.isPending ? (
        <div className="grid gap-2">
          <Skeleton className="h-10" />
          <Skeleton className="h-10" />
        </div>
      ) : projects.isError ? (
        <Empty className="border border-border">
          <EmptyHeader>
            <EmptyTitle>Projects couldn&apos;t load</EmptyTitle>
            <EmptyDescription>{projects.error.message}</EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button variant="outline" onClick={() => projects.refetch()}>
              Try again
            </Button>
          </EmptyContent>
        </Empty>
      ) : (
        <ProjectsTable projects={projects.data} createAction={createButton} />
      )}
      <CreateProjectDialog open={open} onOpenChange={setOpen} organizationId={organization.id} />
    </>
  );
}

const schema = z.object({
  name: z.string().trim().min(2, "Use at least 2 characters").max(120),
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
        toast.error(error instanceof Error ? error.message : "The project couldn't be created.");
    }
  });
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>New project</DialogTitle>
          <DialogDescription>
            Projects start in test mode. Live access needs a verified organisation.
          </DialogDescription>
        </DialogHeader>
        <form onSubmit={onSubmit} noValidate>
          <FieldGroup>
            <Field data-invalid={!!errors.name || undefined}>
              <FieldLabel htmlFor="project-name">Name</FieldLabel>
              <Input
                id="project-name"
                autoFocus
                aria-invalid={!!errors.name || undefined}
                {...form.register("name")}
              />
              <FieldError errors={[errors.name]} />
            </Field>
            <Field data-invalid={!!errors.description || undefined}>
              <FieldLabel htmlFor="project-description">Description (optional)</FieldLabel>
              <Textarea id="project-description" rows={2} {...form.register("description")} />
              <FieldError errors={[errors.description]} />
            </Field>
          </FieldGroup>
          <DialogFooter className="mt-6">
            <Button variant="outline" type="button" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={create.isPending}>
              {create.isPending ? <Spinner data-icon="inline-start" /> : null}
              Create project
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
