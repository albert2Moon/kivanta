"use client";

import { ApiRequestError, type Schemas, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { ColumnDef } from "@tanstack/react-table";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { KpiRow } from "@/components/kivanta/kpi-row";
import { PageHeader } from "@/components/kivanta/page-header";
import { StatusText } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Amount } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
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
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { EnvironmentBadge } from "@/features/organizations/status";
import { ProjectPicker } from "@/features/payments/project-picker";
import { useProjects } from "@/features/projects/queries";
import { browserApi } from "@/lib/api/browser";
import { formatDateTimeEat } from "@/lib/format";

type Item = Schemas["SettlementItem"];
type Balance = Schemas["Balance"];
type Accounts = Schemas["PayoutAccounts"];

/** Balance and payout number for a business (one payee) or a developer
 * project (one payee per project). */
export function BalanceView({ kind }: { kind: "business" | "developer" }) {
  const { organization } = useActiveMembership();
  const projects = useProjects(organization.id);
  const [picked, setPicked] = useState("");
  const projectId = kind === "developer" ? picked || projects.data?.[0]?.id : undefined;
  const ready = kind === "business" || Boolean(projectId);
  const query = { project_id: projectId };
  const settlement = useQuery({
    queryKey: ["organizations", organization.id, "settlement", projectId ?? null],
    enabled: ready,
    refetchInterval: 60_000,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/settlement", {
          params: { path: { organization_id: organization.id }, query },
        }),
      ),
  });

  const noProjects = kind === "developer" && projects.data?.length === 0;
  return (
    <div className="grid gap-6">
      <PageHeader
        title="Balance"
        description={
          kind === "developer"
            ? "Money your project's customers paid, held by Kivanta and paid out to the project's MTN MoMo number."
            : "Money your customers paid, held by Kivanta and paid out to your MTN MoMo number."
        }
      />
      {kind === "developer" && projects.data && projects.data.length > 0 ? (
        <div className="w-64">
          <ProjectPicker
            projects={projects.data}
            value={projectId ?? ""}
            onValueChange={setPicked}
          />
        </div>
      ) : null}
      {noProjects ? (
        <Empty className="border border-border">
          <EmptyHeader>
            <EmptyTitle>No projects yet</EmptyTitle>
            <EmptyDescription>Each project has its own balance and payout number.</EmptyDescription>
          </EmptyHeader>
        </Empty>
      ) : !ready || settlement.isPending ? (
        <Skeleton className="h-40" />
      ) : settlement.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{settlement.error.message}</AlertDescription>
        </Alert>
      ) : (
        <>
          <Balances balances={settlement.data.balances} />
          <PayoutNumber organizationId={organization.id} projectId={projectId} />
          <Collections items={settlement.data.items} />
          <Rules rules={settlement.data.rules} />
        </>
      )}
    </div>
  );
}

function Balances({ balances }: { balances: Balance[] }) {
  const live = balances.find((b) => b.environment === "live");
  const test = balances.find((b) => b.environment === "sandbox");
  const row = (b: Balance) => [
    { label: "Available", value: <Amount value={b.available_minor} size="display" /> },
    {
      label: "Held",
      value: <Amount value={b.pending_minor} size="display" />,
      footnote: b.next_available_at
        ? `Next release ${formatDateTimeEat(b.next_available_at)}`
        : "Nothing held",
    },
    { label: "Paid out", value: <Amount value={b.paid_out_minor} size="display" /> },
    { label: "Kivanta fees", value: <Amount value={b.fees_minor} size="display" /> },
  ];
  return (
    <>
      {live ? (
        <section className="grid gap-3">
          <h2 className="text-heading">Live</h2>
          <KpiRow items={row(live)} />
        </section>
      ) : null}
      {test && (test.pending_minor || test.available_minor || test.fees_minor) ? (
        <section className="grid gap-3">
          <div className="flex items-center gap-2">
            <h2 className="text-heading">Test</h2>
            <TestDataLabel>No real money</TestDataLabel>
          </div>
          <KpiRow items={row(test)} />
        </section>
      ) : null}
    </>
  );
}

function describe(err: unknown) {
  if (err instanceof ApiRequestError && err.details.length > 0) {
    return err.details.map((d) => d.message).join(" ");
  }
  return err instanceof Error ? err.message : "Something went wrong. Try again.";
}

function PayoutNumber({
  organizationId,
  projectId,
}: {
  organizationId: string;
  projectId: string | undefined;
}) {
  const canManage = useCan("payouts.manage");
  const queryClient = useQueryClient();
  const key = ["organizations", organizationId, "payout-account", projectId ?? null];
  const params = { path: { organization_id: organizationId }, query: { project_id: projectId } };
  const accounts = useQuery({
    queryKey: key,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/payout-account", { params }),
      ),
  });
  const [phone, setPhone] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const done = (data: Accounts) => queryClient.setQueryData(key, data);
  const save = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.PUT("/v1/organizations/{organization_id}/payout-account", {
          params,
          body: { phone: phone.trim() },
        }),
      ),
    onSuccess: (data) => {
      done(data);
      setPhone("");
      setConfirming(false);
      toast.success(data.pending ? "Change scheduled" : "Payout number set");
    },
    onError: (e) => {
      setConfirming(false);
      setError(describe(e));
    },
  });
  const cancel = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.DELETE("/v1/organizations/{organization_id}/payout-account/pending", {
          params,
        }),
      ),
    onSuccess: (data) => {
      done(data);
      toast.success("Change cancelled");
    },
    onError: (e) => toast.error(describe(e)),
  });
  if (accounts.isPending) return <Skeleton className="h-32" />;
  if (accounts.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{accounts.error.message}</AlertDescription>
      </Alert>
    );
  const { active, pending } = accounts.data;
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!phone.trim()) return setError("Enter an MTN Mobile Money number.");
    if (active) setConfirming(true);
    else save.mutate();
  };
  return (
    <Card>
      <CardHeader>
        <CardTitle>Payout number</CardTitle>
        <CardDescription>
          The MTN Mobile Money number your balance is paid out to. MTN confirms the number and the
          name it is registered in.
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-4">
        {active ? (
          <div className="grid">
            <span className="font-mono text-code">{active.number}</span>
            <span className="text-ui text-muted-foreground">
              Registered to {active.account_name}
            </span>
          </div>
        ) : (
          <Alert>
            <AlertTitle>No payout number yet</AlertTitle>
            <AlertDescription>
              {canManage
                ? "Add one so your balance can be paid out."
                : "Ask an owner of this organisation to add one."}
            </AlertDescription>
          </Alert>
        )}
        {pending ? (
          <Alert>
            <AlertTitle>
              Changing to {pending.number} ({pending.account_name})
            </AlertTitle>
            <AlertDescription>
              <p>
                Takes effect {formatDateTimeEat(pending.activates_at)}. Until then payouts go to the
                current number. Every owner was emailed.
              </p>
              {canManage ? (
                <Button
                  size="sm"
                  variant="outline"
                  className="mt-2"
                  disabled={cancel.isPending}
                  onClick={() => cancel.mutate()}
                >
                  Cancel change
                </Button>
              ) : null}
            </AlertDescription>
          </Alert>
        ) : null}
        {canManage ? (
          <form onSubmit={submit} noValidate className="grid max-w-md gap-3">
            <Field data-invalid={error ? true : undefined}>
              <FieldLabel htmlFor="payout-phone">
                {active ? "New MTN MoMo number" : "MTN MoMo number"}
              </FieldLabel>
              <Input
                id="payout-phone"
                inputMode="tel"
                value={phone}
                onChange={(e) => {
                  setPhone(e.target.value);
                  setError(null);
                }}
                placeholder="0772 123 456"
                aria-invalid={error ? true : undefined}
              />
              {error ? (
                <FieldError>{error}</FieldError>
              ) : (
                <FieldDescription>
                  {active
                    ? "A change takes 48 hours to take effect, and every owner is emailed."
                    : "Takes effect straight away."}
                </FieldDescription>
              )}
            </Field>
            <div>
              <Button type="submit" disabled={save.isPending}>
                {save.isPending ? <Spinner data-icon="inline-start" /> : null}
                {active ? "Change payout number" : "Set payout number"}
              </Button>
            </div>
          </form>
        ) : null}
      </CardContent>
      <AlertDialog open={confirming} onOpenChange={setConfirming}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Change the payout number?</AlertDialogTitle>
            <AlertDialogDescription>
              Payouts move to the new number in 48 hours. Every owner is emailed and can cancel the
              change before then.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep current number</AlertDialogCancel>
            <AlertDialogAction disabled={save.isPending} onClick={() => save.mutate()}>
              Change payout number
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </Card>
  );
}

function Collections({ items }: { items: Item[] }) {
  const columns = useMemo<ColumnDef<Item, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Collected",
        cell: ({ row }) => (
          <span className="whitespace-nowrap text-muted-foreground">
            {formatDateTimeEat(row.original.created_at)}
          </span>
        ),
      },
      { accessorKey: "description", header: "Description" },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        accessorKey: "gross_minor",
        header: "Paid",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.gross_minor} />,
      },
      {
        accessorKey: "fee_minor",
        header: "Fee",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.fee_minor} />,
      },
      {
        accessorKey: "net_minor",
        header: "You receive",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.net_minor} />,
      },
      {
        id: "state",
        header: "Status",
        cell: ({ row }) =>
          row.original.released_at ? (
            <StatusText tone="on">Available</StatusText>
          ) : (
            <span className="whitespace-nowrap text-muted-foreground">
              Held until {formatDateTimeEat(row.original.available_at)}
            </span>
          ),
      },
    ],
    [],
  );
  return (
    <section className="grid gap-3">
      <h2 className="text-heading">Collections</h2>
      <DataTable
        columns={columns}
        data={items}
        empty={
          <Empty className="border border-border">
            <EmptyHeader>
              <EmptyTitle>No collections yet</EmptyTitle>
              <EmptyDescription>Payments appear here once MTN confirms them.</EmptyDescription>
            </EmptyHeader>
          </Empty>
        }
      />
    </section>
  );
}

function Rules({ rules }: { rules: Schemas["SettlementRules"] }) {
  const pct = (rules.fee_basis_points / 100).toLocaleString("en-UG", { maximumFractionDigits: 2 });
  return (
    <p className="text-ui text-muted-foreground">
      Kivanta&apos;s fee is {pct}% of each payment. Payments are held {rules.hold_hours_new} hours
      during your first {rules.established_after_days} days of collections, then{" "}
      {rules.hold_hours_established} hours. Payouts are at least UGX{" "}
      {rules.minimum_payout_minor.toLocaleString("en-UG")}, and MTN&apos;s transfer fee is taken
      from each payout. Paying out to your number is being connected to MTN and starts in the next
      release; until then your available balance stays here.
    </p>
  );
}
