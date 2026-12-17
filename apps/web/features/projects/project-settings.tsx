"use client";

import type { Project } from "@kivanta/api-client";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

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
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/features/organizations/org-context";
import { useSetProjectStatus, useUpdateProject } from "@/features/projects/queries";

/** Rename, describe, archive and restore a project. The API enforces `projects.manage`. */
export function ProjectSettings({ project }: { project: Project }) {
  const canManage = useCan("projects.manage");
  const router = useRouter();
  const update = useUpdateProject(project.id);
  const setStatus = useSetProjectStatus(project.id);
  const [name, setName] = useState(project.name);
  const [description, setDescription] = useState(project.description ?? "");
  const [error, setError] = useState<string | null>(null);
  const [confirmArchive, setConfirmArchive] = useState(false);
  const archived = project.status === "archived";

  if (!canManage) return null;

  const dirty = name.trim() !== project.name || description.trim() !== (project.description ?? "");

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (name.trim().length < 2) return setError("The name needs at least 2 characters.");
    try {
      await update.mutateAsync({ name: name.trim(), description: description.trim() });
      toast.success("Project saved");
      router.refresh();
    } catch (err) {
      setError(err instanceof Error ? err.message : "The project couldn't be saved.");
    }
  };

  const changeStatus = async (status: "active" | "archived") => {
    try {
      await setStatus.mutateAsync(status);
      toast.success(status === "archived" ? "Project archived" : "Project restored");
      router.refresh();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "The project couldn't be changed.");
    }
    setConfirmArchive(false);
  };

  return (
    <section className="grid gap-6 lg:grid-cols-2">
      <Card>
        <CardHeader>
          <CardTitle>Settings</CardTitle>
          <CardDescription>The slug stays the same when you rename the project.</CardDescription>
        </CardHeader>
        <CardContent>
          <form onSubmit={save} noValidate>
            <FieldGroup>
              {error ? (
                <Alert variant="destructive">
                  <AlertDescription>{error}</AlertDescription>
                </Alert>
              ) : null}
              <Field>
                <FieldLabel htmlFor="project-name">Name</FieldLabel>
                <Input
                  id="project-name"
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  maxLength={120}
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="project-description">Description</FieldLabel>
                <Textarea
                  id="project-description"
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  maxLength={500}
                />
                <FieldDescription>Optional. What this integration is for.</FieldDescription>
              </Field>
              <div>
                <Button type="submit" disabled={!dirty || update.isPending}>
                  {update.isPending ? <Spinner data-icon="inline-start" /> : null}
                  Save changes
                </Button>
              </div>
            </FieldGroup>
          </form>
        </CardContent>
      </Card>
      <Card>
        <CardHeader>
          <CardTitle>{archived ? "Restore project" : "Archive project"}</CardTitle>
          <CardDescription>
            {archived
              ? "Restoring makes its unrevoked keys work again and lets you create new ones."
              : "Archived projects keep their history, but their keys stop working and no new keys can be created. You can restore it later."}
          </CardDescription>
        </CardHeader>
        <CardContent>
          {archived ? (
            <Button
              variant="outline"
              disabled={setStatus.isPending}
              onClick={() => changeStatus("active")}
            >
              Restore project
            </Button>
          ) : (
            <Button
              variant="outline"
              className="text-destructive"
              onClick={() => setConfirmArchive(true)}
            >
              Archive project
            </Button>
          )}
        </CardContent>
      </Card>
      <AlertDialog open={confirmArchive} onOpenChange={setConfirmArchive}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Archive “{project.name}”?</AlertDialogTitle>
            <AlertDialogDescription>
              Every key in this project stops working straight away. Requests using them will be
              rejected until you restore the project.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={setStatus.isPending}
              onClick={() => changeStatus("archived")}
            >
              Archive project
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </section>
  );
}
