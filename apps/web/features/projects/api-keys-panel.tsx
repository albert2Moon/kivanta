"use client";

import type { ApiKey, CreatedApiKey } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { Copy, KeyRound, Plus, RefreshCw } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";

import { DataTable } from "@/components/kivanta/data-table";
import { OptionSelect } from "@/components/kivanta/option-select";
import { StateLabel } from "@/components/kivanta/status-text";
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
import { useCan } from "@/features/organizations/org-context";
import { EnvironmentBadge } from "@/features/organizations/status";
import { useApiKeys, useCreateApiKey, useRevokeApiKey } from "@/features/projects/queries";
import { formatDateTime } from "@/lib/format";

export function ApiKeysPanel({
  projectId,
  liveEnabled,
  archived = false,
}: {
  projectId: string;
  liveEnabled: boolean;
  archived?: boolean;
}) {
  const canManage = useCan("api_keys.manage") && !archived;
  const keys = useApiKeys(projectId);
  const [createOpen, setCreateOpen] = useState(false);
  const [created, setCreated] = useState<CreatedApiKey | null>(null);
  const [revoking, setRevoking] = useState<ApiKey | null>(null);
  const revoke = useRevokeApiKey(projectId);

  const columns = useMemo<ColumnDef<ApiKey, unknown>[]>(
    () => [
      {
        accessorKey: "name",
        header: "Name",
        cell: ({ row }) => <span className="font-medium">{row.original.name}</span>,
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
        accessorFn: (k) => (k.revoked_at ? "revoked" : "active"),
        header: "Status",
        cell: ({ getValue }) => <StateLabel state={getValue() as string} />,
      },
      {
        id: "actions",
        header: () => <span className="sr-only">Actions</span>,
        enableSorting: false,
        cell: ({ row }) =>
          canManage && !row.original.revoked_at ? (
            <div className="text-right">
              <Button
                size="sm"
                variant="ghost"
                className="text-destructive"
                onClick={() => setRevoking(row.original)}
              >
                Revoke
              </Button>
            </div>
          ) : null,
      },
    ],
    [canManage],
  );

  const createButton = canManage ? (
    <Button onClick={() => setCreateOpen(true)}>
      <Plus data-icon="inline-start" /> Create key
    </Button>
  ) : null;

  return (
    <section className="grid gap-3">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="text-heading">API keys</h2>
          <p className="text-ui text-muted-foreground">
            Secret keys for server-to-server requests. Never put them in a browser or mobile app.
            Test keys start with <code className="font-mono text-code">kv_test_</code> and never
            move real money; live keys start with{" "}
            <code className="font-mono text-code">kv_live_</code>.
          </p>
        </div>
        {keys.data && keys.data.length > 0 ? createButton : null}
      </div>
      {keys.isPending ? (
        <Skeleton className="h-24" />
      ) : keys.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{keys.error.message}</AlertDescription>
        </Alert>
      ) : (
        <DataTable
          columns={columns}
          data={keys.data}
          empty={
            <Empty className="border border-border">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <KeyRound />
                </EmptyMedia>
                <EmptyTitle>No API keys</EmptyTitle>
                <EmptyDescription>
                  {archived
                    ? "Restore the project to create keys."
                    : "Create a test key to start integrating."}
                </EmptyDescription>
              </EmptyHeader>
              {createButton ? <EmptyContent>{createButton}</EmptyContent> : null}
            </Empty>
          }
        />
      )}

      <RotationGuidance />
      <CreateKeyDialog
        open={createOpen}
        onOpenChange={setCreateOpen}
        projectId={projectId}
        liveEnabled={liveEnabled}
        onCreated={(key) => {
          setCreateOpen(false);
          setCreated(key);
        }}
      />
      <SecretDialog created={created} onClose={() => setCreated(null)} />
      <AlertDialog open={revoking !== null} onOpenChange={(o) => !o && setRevoking(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Revoke this key?</AlertDialogTitle>
            <AlertDialogDescription>
              “{revoking?.name}” stops working immediately. This can&apos;t be undone.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={revoke.isPending}
              onClick={async () => {
                if (!revoking) return;
                try {
                  await revoke.mutateAsync(revoking.id);
                  toast.success("Key revoked");
                } catch (error) {
                  toast.error(
                    error instanceof Error ? error.message : "The key couldn't be revoked.",
                  );
                }
                setRevoking(null);
              }}
            >
              Revoke key
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </section>
  );
}

function CreateKeyDialog({
  open,
  onOpenChange,
  projectId,
  liveEnabled,
  onCreated,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  projectId: string;
  liveEnabled: boolean;
  onCreated: (key: CreatedApiKey) => void;
}) {
  const create = useCreateApiKey(projectId);
  const [name, setName] = useState("");
  const [environment, setEnvironment] = useState("sandbox");
  const [error, setError] = useState<string | null>(null);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!name.trim()) return setError("Give the key a name.");
    try {
      onCreated(
        await create.mutateAsync({
          name: name.trim(),
          environment: environment as "sandbox" | "live",
        }),
      );
      setName("");
    } catch (err) {
      setError(err instanceof Error ? err.message : "The key couldn't be created.");
    }
  };
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Create API key</DialogTitle>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <Field>
              <FieldLabel htmlFor="key-name">Name</FieldLabel>
              <Input
                id="key-name"
                value={name}
                onChange={(e) => setName(e.target.value)}
                maxLength={80}
                autoFocus
              />
              <FieldDescription>
                Where the key is used, for example “Production server”.
              </FieldDescription>
            </Field>
            <Field>
              <FieldLabel htmlFor="key-env">Environment</FieldLabel>
              <OptionSelect
                id="key-env"
                value={environment}
                onValueChange={setEnvironment}
                options={[
                  { value: "sandbox", label: "Test" },
                  {
                    value: "live",
                    label: liveEnabled ? "Live" : "Live (needs verification)",
                    disabled: !liveEnabled,
                  },
                ]}
              />
              {liveEnabled ? null : (
                <FieldDescription>
                  Live keys need a verified organisation with live access enabled.
                </FieldDescription>
              )}
            </Field>
          </FieldGroup>
          <DialogFooter className="mt-6">
            <Button variant="outline" type="button" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={create.isPending}>
              {create.isPending ? <Spinner data-icon="inline-start" /> : null}
              Create key
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** How to replace a key without downtime. Kivanta never rotates keys for you. */
export function RotationGuidance() {
  return (
    <Alert>
      <RefreshCw />
      <AlertTitle>Rotating a key</AlertTitle>
      <AlertDescription>
        <ol className="list-decimal pl-4">
          <li>Create a new key in the same environment.</li>
          <li>Deploy it to your servers in place of the old one.</li>
          <li>Wait until the old key&apos;s “Last used” time stops changing.</li>
          <li>Revoke the old key. Revoke straight away if a key may have leaked.</li>
        </ol>
      </AlertDescription>
    </Alert>
  );
}

/** Shows the secret exactly once; it lives only in component state and is dropped on close. */
function SecretDialog({
  created,
  onClose,
}: {
  created: CreatedApiKey | null;
  onClose: () => void;
}) {
  const copy = async () => {
    if (!created) return;
    await navigator.clipboard.writeText(created.secret);
    toast.success("Key copied");
  };
  return (
    <Dialog open={created !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Copy your secret key</DialogTitle>
          <DialogDescription>
            This is the only time the full key is shown. Store it in your server&apos;s secret
            manager.
          </DialogDescription>
        </DialogHeader>
        <InputGroup>
          <InputGroupInput
            readOnly
            value={created?.secret ?? ""}
            className="font-mono text-code"
            aria-label="Secret key"
            data-testid="api-key-secret"
          />
          <InputGroupAddon align="inline-end">
            <InputGroupButton onClick={copy} aria-label="Copy key">
              <Copy /> Copy key
            </InputGroupButton>
          </InputGroupAddon>
        </InputGroup>
        <DialogFooter>
          <Button onClick={onClose}>I&apos;ve stored the key</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
