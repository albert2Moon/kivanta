"use client";

import type { ApiKey, CreatedApiKey } from "@kivanta/api-client";
import {
  Badge,
  Button,
  Callout,
  Card,
  CardHeader,
  ConfirmDialog,
  DialogContent,
  DialogRoot,
  EmptyState,
  ErrorState,
  Field,
  Input,
  Select,
  Skeleton,
  TBody,
  TD,
  TH,
  THead,
  TR,
  Table,
} from "@kivanta/ui";
import { Copy, KeyRound, Plus } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";

import { useCan } from "@/features/organizations/org-context";
import { EnvironmentBadge } from "@/features/organizations/status";
import { useApiKeys, useCreateApiKey, useRevokeApiKey } from "@/features/projects/queries";
import { formatDateTime } from "@/lib/format";

export function ApiKeysPanel({
  projectId,
  liveEnabled,
}: {
  projectId: string;
  liveEnabled: boolean;
}) {
  const canManage = useCan("api_keys.manage");
  const keys = useApiKeys(projectId);
  const [createOpen, setCreateOpen] = useState(false);
  const [created, setCreated] = useState<CreatedApiKey | null>(null);
  const [revoking, setRevoking] = useState<ApiKey | null>(null);
  const revoke = useRevokeApiKey(projectId);

  return (
    <Card>
      <CardHeader
        title="API keys"
        description="Secret keys authenticate server-to-server requests. Never use them in browsers or mobile apps."
        actions={
          canManage ? (
            <Button size="sm" onClick={() => setCreateOpen(true)}>
              <Plus /> Create key
            </Button>
          ) : null
        }
      />
      {keys.isPending ? (
        <div className="grid gap-2 p-5">
          <Skeleton className="h-6" />
        </div>
      ) : keys.isError ? (
        <ErrorState description={keys.error.message} onRetry={() => keys.refetch()} />
      ) : keys.data.length === 0 ? (
        <EmptyState
          icon={<KeyRound />}
          title="No API keys"
          description="Create a sandbox key to start integrating."
        />
      ) : (
        <Table>
          <THead>
            <tr>
              <TH>Name</TH>
              <TH>Key</TH>
              <TH>Environment</TH>
              <TH>Last used</TH>
              <TH>Created</TH>
              <TH>
                <span className="sr-only">Actions</span>
              </TH>
            </tr>
          </THead>
          <TBody>
            {keys.data.map((k) => (
              <TR key={k.id} className={k.revoked_at ? "opacity-60" : undefined}>
                <TD className="font-medium">{k.name}</TD>
                <TD>
                  <code className="font-mono text-caption">{k.key_prefix}…</code>
                </TD>
                <TD>
                  <EnvironmentBadge environment={k.environment} />
                </TD>
                <TD className="text-muted-foreground">
                  {k.last_used_at ? formatDateTime(k.last_used_at) : "Never"}
                </TD>
                <TD className="text-muted-foreground">{formatDateTime(k.created_at)}</TD>
                <TD className="text-right">
                  {k.revoked_at ? (
                    <Badge>Revoked</Badge>
                  ) : canManage ? (
                    <Button
                      size="sm"
                      variant="ghost"
                      className="text-destructive"
                      onClick={() => setRevoking(k)}
                    >
                      Revoke
                    </Button>
                  ) : null}
                </TD>
              </TR>
            ))}
          </TBody>
        </Table>
      )}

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
      <ConfirmDialog
        open={revoking !== null}
        onOpenChange={(o) => !o && setRevoking(null)}
        title="Revoke API key?"
        description={`“${revoking?.name}” will stop working immediately. This cannot be undone.`}
        confirmLabel="Revoke key"
        loading={revoke.isPending}
        onConfirm={async () => {
          if (!revoking) return;
          try {
            await revoke.mutateAsync(revoking.id);
            toast.success("API key revoked");
          } catch (error) {
            toast.error(error instanceof Error ? error.message : "Could not revoke the key.");
          }
          setRevoking(null);
        }}
      />
    </Card>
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
  const [environment, setEnvironment] = useState<"sandbox" | "live">("sandbox");
  const [error, setError] = useState<string | null>(null);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!name.trim()) return setError("Give the key a name.");
    try {
      onCreated(await create.mutateAsync({ name: name.trim(), environment }));
      setName("");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not create the key.");
    }
  };
  return (
    <DialogRoot open={open} onOpenChange={onOpenChange}>
      <DialogContent title="Create API key">
        <form onSubmit={submit} noValidate className="grid gap-4">
          {error ? <Callout tone="destructive">{error}</Callout> : null}
          <Field
            label="Name"
            htmlFor="key-name"
            hint="Where the key is used, e.g. “Production server”."
          >
            <Input
              id="key-name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              maxLength={80}
              autoFocus
            />
          </Field>
          <Field
            label="Environment"
            htmlFor="key-env"
            hint={
              liveEnabled
                ? undefined
                : "Live keys require a verified organization with live access enabled."
            }
          >
            <Select
              id="key-env"
              value={environment}
              onChange={(e) => setEnvironment(e.target.value as "sandbox" | "live")}
            >
              <option value="sandbox">Sandbox</option>
              <option value="live" disabled={!liveEnabled}>
                Live{liveEnabled ? "" : " (not available)"}
              </option>
            </Select>
          </Field>
          <div className="mt-2 flex justify-end gap-2">
            <Button variant="outline" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" loading={create.isPending}>
              Create key
            </Button>
          </div>
        </form>
      </DialogContent>
    </DialogRoot>
  );
}

/** Shows the secret exactly once. It is held only in component state and discarded on close. */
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
    toast.success("Copied to clipboard");
  };
  return (
    <DialogRoot open={created !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title="Copy your secret key"
        description="This is the only time the full key is shown. Store it in your server's secret manager."
        footer={<Button onClick={onClose}>I have stored the key</Button>}
      >
        <div className="flex items-center gap-2 rounded-md border border-border bg-muted p-2">
          <code
            className="min-w-0 flex-1 truncate font-mono text-caption"
            data-testid="api-key-secret"
          >
            {created?.secret}
          </code>
          <Button size="sm" variant="outline" onClick={copy} aria-label="Copy secret key">
            <Copy />
          </Button>
        </div>
      </DialogContent>
    </DialogRoot>
  );
}
