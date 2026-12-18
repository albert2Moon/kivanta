"use client";

import type { CreatedEndpoint, WebhookDelivery, WebhookEndpoint } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { Copy, Plus, Webhook } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { OptionSelect } from "@/components/kivanta/option-select";
import { PageHeader } from "@/components/kivanta/page-header";
import { StateLabel } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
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
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from "@/components/ui/input-group";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { CodeBlock } from "@/features/developer/code-block";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { EnvironmentBadge } from "@/features/organizations/status";
import { ProjectPicker } from "@/features/payments/project-picker";
import {
  useWebhookDeliveries,
  useWebhookEndpoints,
  useWebhookMutations,
} from "@/features/payments/queries";
import { useProjects } from "@/features/projects/queries";
import { formatDateTime } from "@/lib/format";

export function WebhooksView() {
  const { organization } = useActiveMembership();
  const canManage = useCan("webhooks.manage");
  const projects = useProjects(organization.id);
  const [projectId, setProjectId] = useState("");
  const activeProject = projectId || projects.data?.[0]?.id;
  const endpoints = useWebhookEndpoints(activeProject);
  const [createOpen, setCreateOpen] = useState(false);
  const [revealed, setRevealed] = useState<RevealedSecret | null>(null);
  const [rotating, setRotating] = useState<WebhookEndpoint | null>(null);
  const [selected, setSelected] = useState<string | null>(null);

  const addButton =
    canManage && activeProject ? (
      <Button onClick={() => setCreateOpen(true)}>
        <Plus data-icon="inline-start" /> Add endpoint
      </Button>
    ) : null;

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Webhooks"
        label={<TestDataLabel />}
        description="Kivanta POSTs a signed event to your endpoints when a payment succeeds, fails or expires."
        actions={endpoints.data && endpoints.data.length > 0 ? addButton : null}
      />
      {projects.data && projects.data.length > 0 ? (
        <div className="w-64">
          <ProjectPicker
            projects={projects.data}
            value={activeProject ?? ""}
            onValueChange={(id) => {
              setProjectId(id);
              setSelected(null);
            }}
          />
        </div>
      ) : null}
      {projects.isPending || (activeProject && endpoints.isPending) ? (
        <Skeleton className="h-32" />
      ) : endpoints.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{endpoints.error.message}</AlertDescription>
        </Alert>
      ) : endpoints.data && endpoints.data.length > 0 && activeProject ? (
        <EndpointsTable
          projectId={activeProject}
          endpoints={endpoints.data}
          canManage={canManage}
          onSelect={setSelected}
          onRotate={setRotating}
        />
      ) : (
        <Empty className="border border-border">
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <Webhook />
            </EmptyMedia>
            <EmptyTitle>No endpoints</EmptyTitle>
            <EmptyDescription>Add an https URL to receive payment events.</EmptyDescription>
          </EmptyHeader>
          {addButton ? <EmptyContent>{addButton}</EmptyContent> : null}
        </Empty>
      )}
      {activeProject && selected ? (
        <DeliveriesTable projectId={activeProject} endpointId={selected} />
      ) : null}
      <VerifyGuide />
      {activeProject ? (
        <CreateEndpointDialog
          projectId={activeProject}
          open={createOpen}
          onOpenChange={setCreateOpen}
          onCreated={(c) => {
            setCreateOpen(false);
            setRevealed({ secret: c.secret, endpoint: c.endpoint, rotated: false });
          }}
        />
      ) : null}
      {activeProject ? (
        <RotateSecretDialog
          projectId={activeProject}
          endpoint={rotating}
          onClose={() => setRotating(null)}
          onRotated={(r) => {
            setRotating(null);
            setRevealed({ secret: r.secret, endpoint: r.endpoint, rotated: true });
          }}
        />
      ) : null}
      <SecretDialog revealed={revealed} onClose={() => setRevealed(null)} />
    </div>
  );
}

function EndpointsTable({
  projectId,
  endpoints,
  canManage,
  onSelect,
  onRotate,
}: {
  projectId: string;
  endpoints: WebhookEndpoint[];
  canManage: boolean;
  onSelect: (id: string) => void;
  onRotate: (endpoint: WebhookEndpoint) => void;
}) {
  const { setStatus } = useWebhookMutations(projectId);
  const columns = useMemo<ColumnDef<WebhookEndpoint, unknown>[]>(
    () => [
      {
        accessorKey: "url",
        header: "URL",
        cell: ({ row }) => (
          <Button
            variant="link"
            className="h-auto p-0 font-mono text-code"
            onClick={() => onSelect(row.original.id)}
          >
            {row.original.url}
          </Button>
        ),
      },
      {
        accessorKey: "environment",
        header: "Environment",
        cell: ({ row }) => <EnvironmentBadge environment={row.original.environment} />,
      },
      {
        accessorKey: "status",
        header: "Status",
        cell: ({ row }) => <StateLabel state={row.original.status} />,
      },
      {
        id: "secret",
        header: "Signing secret",
        enableSorting: false,
        cell: ({ row }) => {
          const { secret_rotated_at, previous_secret_expires_at } = row.original;
          return (
            <div className="grid text-ui">
              <span className="text-muted-foreground">
                {secret_rotated_at
                  ? `Rotated ${formatDateTime(secret_rotated_at)}`
                  : `Created ${formatDateTime(row.original.created_at)}`}
              </span>
              {previous_secret_expires_at ? (
                <span className="text-muted-foreground">
                  Old secret also signs until {formatDateTime(previous_secret_expires_at)}
                </span>
              ) : null}
            </div>
          );
        },
      },
      {
        id: "actions",
        header: () => <span className="sr-only">Actions</span>,
        enableSorting: false,
        cell: ({ row }) =>
          canManage ? (
            <div className="flex justify-end gap-1">
              <Button size="sm" variant="ghost" onClick={() => onRotate(row.original)}>
                Rotate secret
              </Button>
              <Button
                size="sm"
                variant="ghost"
                disabled={setStatus.isPending}
                onClick={async () => {
                  const next = row.original.status === "active" ? "disabled" : "active";
                  try {
                    await setStatus.mutateAsync({ endpointId: row.original.id, status: next });
                    toast.success(next === "active" ? "Endpoint enabled" : "Endpoint disabled");
                  } catch (err) {
                    toast.error(
                      err instanceof Error ? err.message : "Couldn't change the endpoint.",
                    );
                  }
                }}
              >
                {row.original.status === "active" ? "Disable" : "Enable"}
              </Button>
            </div>
          ) : null,
      },
    ],
    [canManage, onSelect, onRotate, setStatus],
  );
  return <DataTable columns={columns} data={endpoints} />;
}

function DeliveriesTable({ projectId, endpointId }: { projectId: string; endpointId: string }) {
  const deliveries = useWebhookDeliveries(projectId, endpointId);
  const columns = useMemo<ColumnDef<WebhookDelivery, unknown>[]>(
    () => [
      {
        accessorKey: "created_at",
        header: "Created",
        cell: ({ row }) => (
          <span className="text-muted-foreground">{formatDateTime(row.original.created_at)}</span>
        ),
      },
      {
        accessorKey: "event_type",
        header: "Event",
        cell: ({ row }) => <code className="font-mono text-code">{row.original.event_type}</code>,
      },
      {
        accessorKey: "status",
        header: "Delivery",
        cell: ({ row }) => <StateLabel state={row.original.status} />,
      },
      { accessorKey: "attempts", header: "Attempts", meta: { numeric: true } },
      {
        id: "result",
        header: "Last result",
        cell: ({ row }) => (
          <span className="text-muted-foreground">
            {row.original.last_error ??
              (row.original.last_status_code ? `HTTP ${row.original.last_status_code}` : "—")}
          </span>
        ),
      },
    ],
    [],
  );
  return (
    <section className="grid gap-3">
      <h2 className="text-heading">Recent deliveries</h2>
      {deliveries.isPending ? (
        <Skeleton className="h-24" />
      ) : deliveries.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{deliveries.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={deliveries.data}
          empty={
            <p className="text-ui text-muted-foreground">
              No events have been sent to this endpoint yet.
            </p>
          }
        />
      )}
    </section>
  );
}

function VerifyGuide() {
  return (
    <section className="grid gap-3">
      <h2 className="text-heading">Verify each event</h2>
      <p className="text-ui text-muted-foreground">
        Every request carries a <code className="font-mono text-code">Kivanta-Signature</code>{" "}
        header. Recompute it over the raw body with your endpoint secret, compare in constant time,
        and reject timestamps older than 5 minutes. While a secret rotation is running the header
        carries two <code className="font-mono text-code">v1</code> signatures, one per secret:
        accept the event if any of them matches. Answer with any 2xx status; other answers are
        retried for up to two days. Use the event <code className="font-mono text-code">id</code> to
        ignore duplicates.
      </p>
      <CodeBlock>{`// Node.js
import crypto from "node:crypto";

function verify(rawBody, header, secret) {
  const pairs = header.split(",").map((p) => p.split("="));
  const t = pairs.find(([k]) => k === "t")?.[1];
  const signatures = pairs.filter(([k]) => k === "v1").map(([, v]) => Buffer.from(v));
  const expected = Buffer.from(
    crypto.createHmac("sha256", secret).update(\`\${t}.\${rawBody}\`).digest("hex"),
  );
  const fresh = Math.abs(Date.now() / 1000 - Number(t)) < 300;
  return (
    fresh &&
    signatures.some((s) => s.length === expected.length && crypto.timingSafeEqual(s, expected))
  );
}`}</CodeBlock>
    </section>
  );
}

function CreateEndpointDialog({
  projectId,
  open,
  onOpenChange,
  onCreated,
}: {
  projectId: string;
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onCreated: (c: CreatedEndpoint) => void;
}) {
  const { create } = useWebhookMutations(projectId);
  const [url, setUrl] = useState("");
  const [environment, setEnvironment] = useState("sandbox");
  const [error, setError] = useState<string | null>(null);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!url.trim().startsWith("https://")) return setError("Use an https URL.");
    try {
      onCreated(
        await create.mutateAsync({
          url: url.trim(),
          environment: environment as "sandbox" | "live",
        }),
      );
      setUrl("");
    } catch (err) {
      setError(err instanceof Error ? err.message : "The endpoint couldn't be added.");
    }
  };
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Add endpoint</DialogTitle>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <Field>
              <FieldLabel htmlFor="hook-url">URL</FieldLabel>
              <Input
                id="hook-url"
                type="url"
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder="https://example.com/webhooks/kivanta"
                autoFocus
              />
              <FieldDescription>Must be https and reachable from the internet.</FieldDescription>
            </Field>
            <Field>
              <FieldLabel htmlFor="hook-env">Environment</FieldLabel>
              <OptionSelect
                id="hook-env"
                value={environment}
                onValueChange={setEnvironment}
                options={[
                  { value: "sandbox", label: "Test" },
                  { value: "live", label: "Live" },
                ]}
              />
              <FieldDescription>
                Events from payments made with keys of this environment.
              </FieldDescription>
            </Field>
          </FieldGroup>
          <DialogFooter className="mt-6">
            <Button variant="outline" type="button" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={create.isPending}>
              {create.isPending ? <Spinner data-icon="inline-start" /> : null}
              Add endpoint
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

type RevealedSecret = { secret: string; endpoint: WebhookEndpoint; rotated: boolean };

const OVERLAP_OPTIONS = [
  { value: "24", label: "Keep the old secret for 24 hours" },
  { value: "72", label: "Keep the old secret for 72 hours" },
  { value: "0", label: "Stop the old secret now" },
];

function RotateSecretDialog({
  projectId,
  endpoint,
  onClose,
  onRotated,
}: {
  projectId: string;
  endpoint: WebhookEndpoint | null;
  onClose: () => void;
  onRotated: (r: { secret: string; endpoint: WebhookEndpoint }) => void;
}) {
  const { rotateSecret } = useWebhookMutations(projectId);
  const [overlap, setOverlap] = useState("24");
  const [error, setError] = useState<string | null>(null);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!endpoint) return;
    setError(null);
    try {
      onRotated(
        await rotateSecret.mutateAsync({
          endpointId: endpoint.id,
          previousSecretValidHours: Number(overlap),
        }),
      );
      setOverlap("24");
    } catch (err) {
      setError(err instanceof Error ? err.message : "The secret couldn't be rotated.");
    }
  };
  return (
    <Dialog
      open={endpoint !== null}
      onOpenChange={(o) => {
        if (!o) {
          setError(null);
          onClose();
        }
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Rotate signing secret</DialogTitle>
          <DialogDescription>
            A new secret signs every event to{" "}
            <span className="font-mono text-code break-all">{endpoint?.url}</span> from now on.
          </DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <Field>
              <FieldLabel htmlFor="rotate-overlap">Old secret</FieldLabel>
              <OptionSelect
                id="rotate-overlap"
                value={overlap}
                onValueChange={setOverlap}
                options={OVERLAP_OPTIONS}
              />
              <FieldDescription>
                {overlap === "0"
                  ? "Events signed only with the new secret will be rejected until your server uses it. Choose this if the old secret has leaked."
                  : "Both secrets sign each event until then, so your server keeps accepting events while you switch it to the new secret."}
              </FieldDescription>
            </Field>
          </FieldGroup>
          <DialogFooter className="mt-6">
            <Button variant="outline" type="button" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={rotateSecret.isPending}>
              {rotateSecret.isPending ? <Spinner data-icon="inline-start" /> : null}
              Rotate secret
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** Shows the signing secret once; it is dropped from memory on close. */
function SecretDialog({
  revealed,
  onClose,
}: {
  revealed: RevealedSecret | null;
  onClose: () => void;
}) {
  const until = revealed?.endpoint.previous_secret_expires_at;
  return (
    <Dialog open={revealed !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            {revealed?.rotated ? "Copy your new signing secret" : "Copy your signing secret"}
          </DialogTitle>
          <DialogDescription>
            This is the only time it is shown. Use it to verify the Kivanta-Signature header.
          </DialogDescription>
        </DialogHeader>
        <InputGroup>
          <InputGroupInput
            readOnly
            value={revealed?.secret ?? ""}
            className="font-mono text-code"
            aria-label="Signing secret"
          />
          <InputGroupAddon align="inline-end">
            <InputGroupButton
              onClick={async () => {
                if (!revealed) return;
                await navigator.clipboard.writeText(revealed.secret);
                toast.success("Secret copied");
              }}
            >
              <Copy /> Copy secret
            </InputGroupButton>
          </InputGroupAddon>
        </InputGroup>
        {revealed?.rotated ? (
          <Alert>
            <AlertTitle>
              {until
                ? `The old secret also signs until ${formatDateTime(until)}`
                : "The old secret no longer signs events"}
            </AlertTitle>
            <AlertDescription>
              Update your server to the new secret
              {until ? " before then." : " now; events it can't verify are retried for two days."}
            </AlertDescription>
          </Alert>
        ) : (
          <Alert>
            <AlertTitle>Test endpoints get test events only</AlertTitle>
            <AlertDescription>Add a separate endpoint for live payments.</AlertDescription>
          </Alert>
        )}
        <DialogFooter>
          <Button onClick={onClose}>I&apos;ve stored the secret</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
