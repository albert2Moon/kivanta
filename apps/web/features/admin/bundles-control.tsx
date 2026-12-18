"use client";

import { type Schemas, unwrap } from "@kivanta/api-client";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";

import { OptionSelect } from "@/components/kivanta/option-select";
import { StatusText } from "@/components/kivanta/status-text";
import { Amount } from "@/components/kivanta/transaction-status-badge";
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
import { Spinner } from "@/components/ui/spinner";
import { browserApi } from "@/lib/api/browser";

type Bundle = Schemas["Bundle"];
const kindLabel = (k: string) => (k === "sms" ? "SMS" : "email");
const toNumber = (v: string) => Number(v.replace(/[,\s]/g, ""));

/** Bundles and prices; super admins edit them (audited). */
export function BundlesEditor({ bundles }: { bundles: Bundle[] }) {
  const [editing, setEditing] = useState<Bundle | "new" | null>(null);
  return (
    <div className="grid gap-4">
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-5">
        {bundles.map((b) => (
          <div key={b.code} className="grid gap-1 rounded-lg border border-border bg-card p-4">
            <span className="font-mono text-code text-muted-foreground">{b.code}</span>
            <span className="text-ui font-medium">
              {b.credits.toLocaleString("en-UG")} {kindLabel(b.kind)}
            </span>
            <Amount value={b.amount_minor} />
            <StatusText tone={b.active ? "on" : "off"}>
              {b.active ? "On sale" : "Off sale"}
            </StatusText>
            <div className="pt-2">
              <Button variant="outline" size="sm" onClick={() => setEditing(b)}>
                Edit
              </Button>
            </div>
          </div>
        ))}
      </div>
      <div>
        <Button variant="outline" onClick={() => setEditing("new")}>
          <Plus data-icon="inline-start" /> Add bundle
        </Button>
      </div>
      {editing ? (
        <BundleDialog
          bundle={editing === "new" ? null : editing}
          onClose={() => setEditing(null)}
        />
      ) : null}
    </div>
  );
}

function BundleDialog({ bundle, onClose }: { bundle: Bundle | null; onClose: () => void }) {
  const queryClient = useQueryClient();
  const [form, setForm] = useState({
    code: bundle?.code ?? "",
    kind: bundle?.kind ?? "sms",
    credits: bundle ? String(bundle.credits) : "",
    amount: bundle ? String(bundle.amount_minor) : "",
    active: bundle?.active ?? true,
  });
  const [error, setError] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: async () => {
      const credits = toNumber(form.credits);
      const amount_minor = toNumber(form.amount);
      return bundle
        ? unwrap(
            await browserApi.PUT("/v1/admin/credit-bundles/{code}", {
              params: { path: { code: bundle.code } },
              body: { credits, amount_minor, active: form.active },
            }),
          )
        : unwrap(
            await browserApi.POST("/v1/admin/credit-bundles", {
              body: {
                code: form.code,
                kind: form.kind as "sms" | "email",
                credits,
                amount_minor,
              },
            }),
          );
    },
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["admin", "credits"] }),
  });
  const credits = toNumber(form.credits);
  const amount = toNumber(form.amount);
  const perCredit = credits > 0 && amount > 0 ? amount / credits : null;

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      await save.mutateAsync();
      toast.success(bundle ? "Bundle saved" : "Bundle added");
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "The bundle couldn't be saved.");
    }
  };

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{bundle ? `Edit ${bundle.code}` : "Add bundle"}</DialogTitle>
          <DialogDescription>
            Changes apply to new purchases straight away; purchases already made keep their price.
            Recorded in the audit log.
          </DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            {bundle ? null : (
              <>
                <Field>
                  <FieldLabel htmlFor="bundle-code">Code</FieldLabel>
                  <Input
                    id="bundle-code"
                    className="font-mono"
                    placeholder="sms_5000"
                    value={form.code}
                    onChange={(e) => setForm({ ...form, code: e.target.value })}
                  />
                  <FieldDescription>
                    Lowercase letters, digits and _. It can&apos;t be changed later.
                  </FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="bundle-kind">Credits for</FieldLabel>
                  <OptionSelect
                    id="bundle-kind"
                    value={form.kind}
                    onValueChange={(kind) => setForm({ ...form, kind: kind as "sms" | "email" })}
                    options={[
                      { value: "sms", label: "SMS" },
                      { value: "email", label: "Email" },
                    ]}
                  />
                </Field>
              </>
            )}
            <Field>
              <FieldLabel htmlFor="bundle-credits">Credits</FieldLabel>
              <Input
                id="bundle-credits"
                inputMode="numeric"
                value={form.credits}
                onChange={(e) => setForm({ ...form, credits: e.target.value })}
              />
            </Field>
            <Field>
              <FieldLabel htmlFor="bundle-amount">Price (UGX)</FieldLabel>
              <Input
                id="bundle-amount"
                inputMode="numeric"
                value={form.amount}
                onChange={(e) => setForm({ ...form, amount: e.target.value })}
              />
              <FieldDescription>
                {perCredit === null
                  ? "UGX 500 to 10,000,000."
                  : `UGX ${perCredit.toLocaleString("en-UG", { maximumFractionDigits: 2 })} per ${kindLabel(form.kind)} credit.`}
              </FieldDescription>
            </Field>
            {bundle ? (
              <Field>
                <FieldLabel htmlFor="bundle-active">Sale</FieldLabel>
                <OptionSelect
                  id="bundle-active"
                  value={form.active ? "on" : "off"}
                  onValueChange={(v) => setForm({ ...form, active: v === "on" })}
                  options={[
                    { value: "on", label: "On sale" },
                    { value: "off", label: "Off sale (hidden from organisations)" },
                  ]}
                />
              </Field>
            ) : null}
            <DialogFooter>
              <Button type="button" variant="outline" onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" disabled={save.isPending}>
                {save.isPending ? <Spinner data-icon="inline-start" /> : null}
                Save
              </Button>
            </DialogFooter>
          </FieldGroup>
        </form>
      </DialogContent>
    </Dialog>
  );
}
