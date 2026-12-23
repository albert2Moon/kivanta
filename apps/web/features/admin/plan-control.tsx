"use client";

import { ApiRequestError, type Schemas, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "sonner";

import { OptionSelect } from "@/components/kivanta/option-select";
import { StatusText } from "@/components/kivanta/status-text";
import { Amount } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { cn } from "@/lib/utils";
import {
  Field,
  FieldDescription,
  FieldGroup,
  FieldLabel,
  FieldLegend,
  FieldSet,
} from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { Textarea } from "@/components/ui/textarea";
import { featureLabel, feePercent, limitLabel, limitValue } from "@/features/billing/plan-labels";
import { browserApi } from "@/lib/api/browser";
import { formatDate } from "@/lib/format";

type OrgPlan = Schemas["OrganizationPlan"];
type Dialogs = "plan" | "overrides" | "addons" | "hold" | null;

async function ensureOk(result: { error?: unknown; response: Response }) {
  if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
}

function describe(err: unknown) {
  if (err instanceof ApiRequestError && err.details.length > 0) {
    return err.details.map((d) => d.message).join(" ");
  }
  return err instanceof Error ? err.message : "Something went wrong. Try again.";
}

/** Control: an organisation's plan, Enterprise terms, add-ons and holding period. */
export function OrganizationPlanControl({
  organizationId,
  canManage,
}: {
  organizationId: string;
  canManage: boolean;
}) {
  const key = ["admin", "organizations", organizationId, "plan"];
  const plan = useQuery({
    queryKey: key,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/organizations/{organization_id}/plan", {
          params: { path: { organization_id: organizationId } },
        }),
      ),
  });
  const [dialog, setDialog] = useState<Dialogs>(null);

  if (plan.isPending) return <Skeleton className="h-48" />;
  if (plan.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{plan.error.message}</AlertDescription>
      </Alert>
    );
  const p = plan.data;
  const e = p.effective;
  const pending = e.pending_plan_code
    ? (p.plans.find((x) => x.code === e.pending_plan_code)?.name ?? e.pending_plan_code)
    : null;
  const close = () => setDialog(null);

  return (
    <Card>
      <CardHeader>
        <CardTitle>Plan</CardTitle>
        <CardAction>
          {e.overridden ? <StatusText tone="off">Custom terms</StatusText> : null}
        </CardAction>
      </CardHeader>
      <CardContent className="grid gap-4 text-ui">
        <dl className="grid gap-x-8 gap-y-3 sm:grid-cols-2">
          <Item label="Plan" value={e.plan_name} />
          <Item label="Per month" value={<Amount value={e.monthly_amount_minor} />} />
          <Item label="Collection fee" value={feePercent(e.collection_fee_bps)} />
          <Item
            label="Holding period"
            value={`${p.hold.hold_hours} hours${p.hold.fixed_by_staff ? " (fixed by staff)" : ""}`}
          />
        </dl>
        {pending ? (
          <p className="text-muted-foreground">
            Moves to {pending} on {formatDate(e.pending_from)}.
          </p>
        ) : null}
        {p.hold.fixed_by_staff && p.hold.note ? (
          <p className="text-muted-foreground">Hold note: {p.hold.note}</p>
        ) : null}
        {e.addons.length > 0 ? (
          <p>Add-ons: {e.addons.map((a) => `${a.quantity} × ${a.name}`).join(", ")}</p>
        ) : null}
        <p className="text-caption text-muted-foreground">
          {p.hold.days_live == null ? "No live payments yet." : `${p.hold.days_live} days live, `}
          {p.hold.days_live == null ? null : (
            <>
              <Amount value={p.hold.settled_live_minor} /> settled, {p.hold.open_risk_flags} open
              risk flags.
            </>
          )}
        </p>
        {canManage ? (
          <div className="flex flex-wrap gap-2">
            <Button size="sm" variant="outline" onClick={() => setDialog("plan")}>
              Change plan
            </Button>
            <Button size="sm" variant="outline" onClick={() => setDialog("overrides")}>
              Custom terms
            </Button>
            <Button size="sm" variant="outline" onClick={() => setDialog("addons")}>
              Add-ons
            </Button>
            <Button size="sm" variant="outline" onClick={() => setDialog("hold")}>
              Holding period
            </Button>
          </div>
        ) : null}
      </CardContent>
      {dialog === "plan" ? (
        <PlanDialog organizationId={organizationId} data={p} queryKey={key} onClose={close} />
      ) : null}
      {dialog === "overrides" ? (
        <OverridesDialog organizationId={organizationId} data={p} queryKey={key} onClose={close} />
      ) : null}
      {dialog === "addons" ? (
        <AddonsDialog organizationId={organizationId} data={p} queryKey={key} onClose={close} />
      ) : null}
      {dialog === "hold" ? (
        <HoldDialog organizationId={organizationId} data={p} queryKey={key} onClose={close} />
      ) : null}
    </Card>
  );
}

function Item({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="text-caption text-muted-foreground">{label}</dt>
      <dd className="mt-0.5">{value}</dd>
    </div>
  );
}

interface DialogProps {
  organizationId: string;
  data: OrgPlan;
  queryKey: string[];
  onClose: () => void;
}

/** A mutation that refreshes the plan and closes the dialog on success. */
function useSave(queryKey: string[], onClose: () => void, done: string) {
  const queryClient = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const run = useMutation({
    mutationFn: async (send: () => Promise<{ error?: unknown; response: Response }>) =>
      ensureOk(await send()),
    onSuccess: async () => {
      toast.success(done);
      await queryClient.invalidateQueries({ queryKey });
      onClose();
    },
    onError: (e) => setError(describe(e)),
  });
  return { run, error, setError };
}

function Shell({
  title,
  description,
  error,
  busy,
  onClose,
  onSubmit,
  submit,
  wide = false,
  children,
}: {
  title: string;
  description: string;
  error: string | null;
  busy: boolean;
  onClose: () => void;
  onSubmit: () => void;
  submit: string;
  /** A wider dialog for long forms; the footer stays in view while scrolling. */
  wide?: boolean;
  children: React.ReactNode;
}) {
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        className={cn("max-h-[90vh] overflow-y-auto", wide && "gap-6 p-6 pb-0 sm:max-w-2xl")}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <form
          noValidate
          onSubmit={(ev) => {
            ev.preventDefault();
            onSubmit();
          }}
        >
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            {children}
            <DialogFooter
              className={cn(
                wide && "sticky bottom-0 -mx-6 border-t border-border bg-popover px-6 py-4",
              )}
            >
              <Button type="button" variant="outline" onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" disabled={busy}>
                {busy ? <Spinner data-icon="inline-start" /> : null}
                {submit}
              </Button>
            </DialogFooter>
          </FieldGroup>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function PlanDialog({ organizationId, data, queryKey, onClose }: DialogProps) {
  const [code, setCode] = useState(data.effective.plan_code);
  const { run, error } = useSave(queryKey, onClose, "Plan changed");
  return (
    <Shell
      title="Change plan"
      description="A dearer plan applies now, with the rest of the month added to the next invoice. A cheaper one applies from the 1st of next month. Nothing is deleted."
      error={error}
      busy={run.isPending}
      onClose={onClose}
      submit="Change plan"
      onSubmit={() =>
        run.mutate(() =>
          browserApi.PUT("/v1/admin/organizations/{organization_id}/plan", {
            params: { path: { organization_id: organizationId } },
            body: { plan_code: code },
          }),
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="plan-code">Plan</FieldLabel>
        <OptionSelect
          id="plan-code"
          value={code}
          onValueChange={setCode}
          options={data.plans.map((p) => ({
            value: p.code,
            label: p.staff_only ? `${p.name} (staff only)` : p.name,
          }))}
        />
        <FieldDescription>
          Enterprise starts from Scale&apos;s limits; set its price and terms under Custom terms.
        </FieldDescription>
      </Field>
    </Shell>
  );
}

const toNumber = (v: string) => (v.trim() === "" ? null : Number(v));

function OverridesDialog({ organizationId, data, queryKey, onClose }: DialogProps) {
  const o = data.overrides;
  const [monthly, setMonthly] = useState(o?.monthly_amount_minor?.toString() ?? "");
  const [fee, setFee] = useState(o?.collection_fee_bps?.toString() ?? "");
  // "" = plan's own value, "unlimited" = no limit, otherwise a number.
  const [limits, setLimits] = useState<Record<string, string>>(() =>
    Object.fromEntries(
      Object.entries(o?.limits ?? {}).map(([k, v]) => [k, v == null ? "unlimited" : String(v)]),
    ),
  );
  const [features, setFeatures] = useState<Record<string, string>>(() =>
    Object.fromEntries(Object.entries(o?.features ?? {}).map(([k, v]) => [k, v ? "on" : "off"])),
  );
  const { run, error, setError } = useSave(queryKey, onClose, "Terms saved");
  const submit = () => {
    const limitBody: Record<string, number | null> = {};
    for (const [k, v] of Object.entries(limits)) {
      if (v.trim() === "") continue;
      if (v === "unlimited") limitBody[k] = null;
      else if (Number.isInteger(Number(v)) && Number(v) >= 0) limitBody[k] = Number(v);
      else return setError(`${limitLabel(k)} must be a whole number or "unlimited".`);
    }
    const featureBody: Record<string, boolean> = {};
    for (const [k, v] of Object.entries(features)) if (v) featureBody[k] = v === "on";
    run.mutate(() =>
      browserApi.PUT("/v1/admin/organizations/{organization_id}/plan/overrides", {
        params: { path: { organization_id: organizationId } },
        body: {
          monthly_amount_minor: toNumber(monthly),
          collection_fee_bps: toNumber(fee),
          limits: limitBody,
          features: featureBody,
        },
      }),
    );
  };
  return (
    <Shell
      title="Custom terms"
      description="Leave a field empty to keep the plan's own value. Saving with everything empty removes the custom terms. A fee change applies to payments created from now on."
      error={error}
      busy={run.isPending}
      onClose={onClose}
      submit="Save terms"
      onSubmit={submit}
      wide
    >
      <FieldSet>
        <FieldLegend>Pricing</FieldLegend>
        <div className="grid items-start gap-4 sm:grid-cols-2">
          <Field>
            <FieldLabel htmlFor="ov-monthly">Price per month (UGX)</FieldLabel>
            <Input
              id="ov-monthly"
              inputMode="numeric"
              value={monthly}
              onChange={(ev) => setMonthly(ev.target.value)}
            />
          </Field>
          <Field>
            <FieldLabel htmlFor="ov-fee">Collection fee (basis points)</FieldLabel>
            <Input
              id="ov-fee"
              inputMode="numeric"
              value={fee}
              onChange={(ev) => setFee(ev.target.value)}
            />
            <FieldDescription>250 is 2.5%.</FieldDescription>
          </Field>
        </div>
      </FieldSet>
      <FieldSet>
        <FieldLegend>Limits</FieldLegend>
        <FieldDescription>
          A whole number, or &ldquo;unlimited&rdquo;. The grey value is what applies now.
        </FieldDescription>
        <div className="grid items-end gap-x-4 gap-y-5 sm:grid-cols-3">
          {data.limit_keys.map((k) => (
            <Field key={k}>
              <FieldLabel htmlFor={`ov-${k}`}>{limitLabel(k)}</FieldLabel>
              <Input
                id={`ov-${k}`}
                value={limits[k] ?? ""}
                placeholder={limitValue(data.effective.limits[k])}
                onChange={(ev) => setLimits((l) => ({ ...l, [k]: ev.target.value }))}
              />
            </Field>
          ))}
        </div>
      </FieldSet>
      <FieldSet>
        <FieldLegend>Features</FieldLegend>
        <div className="grid items-end gap-x-4 gap-y-5 sm:grid-cols-2">
          {data.feature_keys.map((k) => (
            <Field key={k}>
              <FieldLabel htmlFor={`ft-${k}`}>{featureLabel(k)}</FieldLabel>
              <OptionSelect
                id={`ft-${k}`}
                value={features[k] || "plan"}
                onValueChange={(v) => setFeatures((f) => ({ ...f, [k]: v === "plan" ? "" : v }))}
                options={[
                  { value: "plan", label: "Plan's own" },
                  { value: "on", label: "On" },
                  { value: "off", label: "Off" },
                ]}
              />
            </Field>
          ))}
        </div>
      </FieldSet>
    </Shell>
  );
}

function AddonsDialog({ organizationId, data, queryKey, onClose }: DialogProps) {
  const [quantities, setQuantities] = useState<Record<string, string>>(() =>
    Object.fromEntries(
      data.addons.map((a) => [
        a.code,
        String(data.effective.addons.find((x) => x.code === a.code)?.quantity ?? 0),
      ]),
    ),
  );
  const { run, error } = useSave(queryKey, onClose, "Add-ons saved");
  const submit = () =>
    run.mutate(async () => {
      for (const addon of data.addons) {
        const now = data.effective.addons.find((x) => x.code === addon.code)?.quantity ?? 0;
        const want = Number(quantities[addon.code] ?? 0);
        if (want === now) continue;
        const result = await browserApi.PUT(
          "/v1/admin/organizations/{organization_id}/plan/addons/{addon_code}",
          {
            params: { path: { organization_id: organizationId, addon_code: addon.code } },
            body: { quantity: want },
          },
        );
        if (!result.response.ok) return result;
      }
      return { response: new Response(null, { status: 204 }) };
    });
  return (
    <Shell
      title="Add-ons"
      description="Billed on the next monthly invoice. 0 removes an add-on."
      error={error}
      busy={run.isPending}
      onClose={onClose}
      submit="Save add-ons"
      onSubmit={submit}
    >
      {data.addons.map((a) => (
        <Field key={a.code}>
          <FieldLabel htmlFor={`ad-${a.code}`}>{a.name}</FieldLabel>
          <Input
            id={`ad-${a.code}`}
            inputMode="numeric"
            value={quantities[a.code] ?? "0"}
            onChange={(ev) => setQuantities((q) => ({ ...q, [a.code]: ev.target.value }))}
          />
          <FieldDescription>
            <Amount value={a.monthly_amount_minor} /> a month each. Offered on:{" "}
            {a.plans
              .map((code) => data.plans.find((p) => p.code === code)?.name ?? code)
              .join(", ")}
            .
          </FieldDescription>
        </Field>
      ))}
    </Shell>
  );
}

function HoldDialog({ organizationId, data, queryKey, onClose }: DialogProps) {
  const fixed = data.hold.fixed_by_staff;
  const [hours, setHours] = useState(fixed ? String(data.hold.hold_hours) : "");
  const [note, setNote] = useState(data.hold.note ?? "");
  const { run, error } = useSave(queryKey, onClose, "Holding period saved");
  const send = (body: { hold_hours: number | null; note: string }) =>
    run.mutate(() =>
      browserApi.PUT("/v1/admin/organizations/{organization_id}/hold", {
        params: { path: { organization_id: organizationId } },
        body,
      }),
    );
  return (
    <Shell
      title="Holding period"
      description="How long new collections are held before they can be paid out. Without a fixed value it is 48 hours, or 24 once the organisation is established, and back to 48 while a risk flag is open."
      error={error}
      busy={run.isPending}
      onClose={onClose}
      submit="Fix holding period"
      onSubmit={() => send({ hold_hours: toNumber(hours), note })}
    >
      <Field>
        <FieldLabel htmlFor="hold-hours">Hours</FieldLabel>
        <Input
          id="hold-hours"
          inputMode="numeric"
          value={hours}
          onChange={(ev) => setHours(ev.target.value)}
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="hold-note">Reason</FieldLabel>
        <Textarea id="hold-note" value={note} onChange={(ev) => setNote(ev.target.value)} />
        <FieldDescription>Kept in the audit log.</FieldDescription>
      </Field>
      {fixed ? (
        <Button
          type="button"
          variant="outline"
          disabled={run.isPending}
          onClick={() => send({ hold_hours: null, note: "" })}
        >
          Return to the earned rule
        </Button>
      ) : null}
    </Shell>
  );
}
