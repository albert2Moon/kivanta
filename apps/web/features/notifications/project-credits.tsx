"use client";

import type { ProjectCredits } from "@kivanta/api-client";
import { useState } from "react";
import { toast } from "sonner";

import { OptionSelect } from "@/components/kivanta/option-select";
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
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import {
  useCredits,
  useMoveProjectCredits,
  useProjectCredits,
} from "@/features/notifications/queries";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";

type Kind = "sms" | "email";
const kindLabel = (kind: Kind) => (kind === "sms" ? "SMS" : "email");
const count = (n: number) => n.toLocaleString("en-UG");

/** Credits set aside per project, so one integration can't use up the rest. */
export function ProjectCreditsSection() {
  const { organization } = useActiveMembership();
  const canManage = useCan("credits.manage");
  const projects = useProjectCredits(organization.id);
  const [moving, setMoving] = useState<{ project: ProjectCredits; kind: Kind } | null>(null);

  return (
    <section className="grid gap-3">
      <div className="grid gap-1">
        <h2 className="text-heading">Projects</h2>
        <p className="text-ui text-muted-foreground">
          By default every project shares the organisation&apos;s credits. Set credits aside for a
          project to cap what its API keys can send: it then uses only its own credits, and failed
          messages are refunded to it.
        </p>
      </div>
      {projects.isPending ? (
        <Skeleton className="h-24" />
      ) : projects.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{projects.error.message}</AlertDescription>
        </Alert>
      ) : projects.data.length === 0 ? (
        <p className="text-ui text-muted-foreground">No active projects yet.</p>
      ) : (
        <div className="overflow-x-auto rounded-md border border-border">
          <table className="w-full text-ui">
            <thead>
              <tr className="text-caption text-muted-foreground">
                <th className="px-3 py-2 text-left font-normal">Project</th>
                <th className="px-3 py-2 text-left font-normal">SMS credits</th>
                <th className="px-3 py-2 text-left font-normal">Email credits</th>
              </tr>
            </thead>
            <tbody>
              {projects.data.map((p) => (
                <tr key={p.project_id} className="border-t border-border">
                  <td className="px-3 py-2 font-medium">{p.name}</td>
                  {(["sms", "email"] as const).map((kind) => {
                    const own = p[kind];
                    return (
                      <td key={kind} className="px-3 py-2">
                        <div className="flex items-center gap-3">
                          <span
                            className={
                              own == null ? "text-muted-foreground" : "font-mono tabular-nums"
                            }
                          >
                            {own == null ? "Shared" : count(own)}
                          </span>
                          {canManage ? (
                            <Button
                              variant="outline"
                              size="sm"
                              onClick={() => setMoving({ project: p, kind })}
                            >
                              {own == null ? "Set aside" : "Change"}
                            </Button>
                          ) : null}
                        </div>
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {moving ? (
        <MoveDialog project={moving.project} kind={moving.kind} onClose={() => setMoving(null)} />
      ) : null}
    </section>
  );
}

function MoveDialog({
  project,
  kind,
  onClose,
}: {
  project: ProjectCredits;
  kind: Kind;
  onClose: () => void;
}) {
  const { organization } = useActiveMembership();
  const balances = useCredits(organization.id).data?.balances;
  const { move, close } = useMoveProjectCredits(organization.id);
  const own = project[kind];
  const shared = balances ? balances[kind] : null;
  const [action, setAction] = useState<"allocate" | "return">("allocate");
  const [amount, setAmount] = useState("");
  const [error, setError] = useState<string | null>(null);
  const busy = move.isPending || close.isPending;

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    const credits = Number(amount.replace(/[,\s]/g, ""));
    if (!Number.isInteger(credits) || credits < 1) {
      setError("Enter a whole number of credits.");
      return;
    }
    try {
      await move.mutateAsync({ projectId: project.project_id, action, kind, credits });
      toast.success(
        action === "allocate"
          ? `${count(credits)} ${kindLabel(kind)} credits set aside for ${project.name}`
          : `${count(credits)} ${kindLabel(kind)} credits returned`,
      );
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "The credits couldn't be moved.");
    }
  };

  const stopSettingAside = async () => {
    setError(null);
    try {
      await close.mutateAsync({ projectId: project.project_id, kind });
      toast.success(`${project.name} shares the organisation's ${kindLabel(kind)} credits again`);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Couldn't change this.");
    }
  };

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            {kind === "sms" ? "SMS" : "Email"} credits for {project.name}
          </DialogTitle>
          <DialogDescription>
            Organisation: {shared === null ? "…" : count(shared)} · This project:{" "}
            {own == null ? "shares the organisation's" : count(own)}
          </DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            {own != null ? (
              <Field>
                <FieldLabel htmlFor="pc-action">Move</FieldLabel>
                <OptionSelect
                  id="pc-action"
                  value={action}
                  onValueChange={(v) => setAction(v as "allocate" | "return")}
                  options={[
                    { value: "allocate", label: "From the organisation to this project" },
                    { value: "return", label: "From this project back to the organisation" },
                  ]}
                />
              </Field>
            ) : null}
            <Field>
              <FieldLabel htmlFor="pc-amount">Credits</FieldLabel>
              <Input
                id="pc-amount"
                inputMode="numeric"
                value={amount}
                onChange={(e) => setAmount(e.target.value)}
              />
              <FieldDescription>
                {own == null
                  ? "Once set aside, this project's API keys send only from these credits."
                  : "Credits stay in your organisation; you can move them back at any time."}
              </FieldDescription>
            </Field>
            <DialogFooter className="sm:justify-between">
              {own != null ? (
                <Button type="button" variant="ghost" disabled={busy} onClick={stopSettingAside}>
                  Share organisation credits again
                </Button>
              ) : (
                <span />
              )}
              <div className="flex gap-2">
                <Button type="button" variant="outline" onClick={onClose}>
                  Cancel
                </Button>
                <Button type="submit" disabled={busy}>
                  {move.isPending ? <Spinner data-icon="inline-start" /> : null}
                  {action === "allocate" ? "Set aside" : "Return"}
                </Button>
              </div>
            </DialogFooter>
          </FieldGroup>
        </form>
      </DialogContent>
    </Dialog>
  );
}
