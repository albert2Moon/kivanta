"use client";

import { ApiRequestError, type Schemas, unwrap } from "@kivanta/api-client";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "sonner";

import { OptionSelect } from "@/components/kivanta/option-select";
import { Alert, AlertDescription } from "@/components/ui/alert";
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

type Connection = Schemas["ProviderConnection"];
type Provider = "mtn_momo_ug" | "mtn_momo_disbursement_ug" | "africastalking" | "airtel_money_ug";
type Environment = "sandbox" | "live";

const names: Record<Provider, string> = {
  mtn_momo_ug: "MTN MoMo",
  mtn_momo_disbursement_ug: "MTN MoMo payouts",
  africastalking: "Africa's Talking",
  airtel_money_ug: "Airtel Money",
};
const isMtn = (p: Provider) => p === "mtn_momo_ug" || p === "mtn_momo_disbursement_ug";
const usedFor: Record<Provider, string> = {
  mtn_momo_ug: "payments",
  mtn_momo_disbursement_ug: "payouts",
  africastalking: "SMS",
  airtel_money_ug: "payments",
};

const envName: Record<Environment, string> = { sandbox: "test", live: "live" };

function path(c: Connection) {
  return {
    provider: c.provider as Provider,
    environment: (c.environment ?? "sandbox") as Environment,
  };
}

function useRefresh() {
  const queryClient = useQueryClient();
  return () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: ["admin", "providers"] }),
      queryClient.invalidateQueries({ queryKey: ["admin", "notifications"] }),
    ]);
}

/** Set up, test and remove one connection's credentials. Super admins only: the
 * API refuses everyone else. */
export function ConnectionActions({ connection }: { connection: Connection }) {
  const [editing, setEditing] = useState(false);
  const [removing, setRemoving] = useState(false);
  const refresh = useRefresh();
  const params = { params: { path: path(connection) } };
  const check = useMutation({
    mutationFn: async () =>
      unwrap(await browserApi.POST("/v1/admin/providers/{provider}/{environment}/check", params)),
    onSuccess: (r) => (r.ok ? toast.success(r.message) : toast.error(r.message)),
    onError: (e) => toast.error(e.message),
  });
  const remove = useMutation({
    mutationFn: async () => {
      const result = await browserApi.DELETE(
        "/v1/admin/providers/{provider}/{environment}/credentials",
        params,
      );
      if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
    },
    onSuccess: async () => {
      setRemoving(false);
      toast.success("Stored credentials removed");
      await refresh();
    },
    onError: (e) => toast.error(e.message),
  });
  if (!connection.editable) return null;
  return (
    <div className="flex justify-end gap-1">
      {connection.configured ? (
        <Button size="sm" variant="ghost" disabled={check.isPending} onClick={() => check.mutate()}>
          {check.isPending ? <Spinner data-icon="inline-start" /> : null}
          Test
        </Button>
      ) : null}
      <Button size="sm" variant="ghost" onClick={() => setEditing(true)}>
        {connection.source === "control" ? "Edit" : "Set up"}
      </Button>
      {connection.source === "control" ? (
        <Button size="sm" variant="ghost" onClick={() => setRemoving(true)}>
          Remove
        </Button>
      ) : null}
      <CredentialsDialog
        // Remount on every open, so typed secrets never linger in the form.
        key={editing ? "open" : "closed"}
        connection={connection}
        open={editing}
        onOpenChange={setEditing}
        onSaved={refresh}
      />
      <AlertDialog open={removing} onOpenChange={setRemoving}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Remove stored credentials?</AlertDialogTitle>
            <AlertDialogDescription>
              {names[path(connection).provider]} ({envName[path(connection).environment]}) goes back
              to the server&apos;s environment file. If that has no credentials for it,
              {path(connection).provider === "africastalking"
                ? " SMS in this environment stops being sent."
                : ` ${usedFor[path(connection).provider]} in this environment stop working.`}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              disabled={remove.isPending}
              onClick={() => remove.mutate()}
            >
              Remove
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

type Form = Record<
  | "api_user"
  | "target_environment"
  | "callback_url"
  | "subscription_key"
  | "api_key"
  | "username"
  | "sender_id"
  | "client_id"
  | "client_secret"
  | "disbursement_pin",
  string
> & { message_signing: boolean };

function initial(c: Connection): Form {
  const s = (c.source === "control" ? (c.settings ?? {}) : {}) as Record<string, unknown>;
  const text = (k: string) => (typeof s[k] === "string" ? (s[k] as string) : "");
  const sandbox = c.environment === "sandbox";
  return {
    api_user: text("api_user"),
    target_environment: text("target_environment") || (sandbox ? "sandbox" : ""),
    callback_url: text("callback_url"),
    subscription_key: "",
    api_key: "",
    username: text("username") || (sandbox ? "sandbox" : ""),
    sender_id: text("sender_id"),
    client_id: "",
    client_secret: "",
    disbursement_pin: "",
    message_signing: s.message_signing === true,
  };
}

const fieldLabel: Record<string, string> = {
  api_user: "API user",
  target_environment: "Target environment",
  callback_url: "Callback URL",
  subscription_key: "Subscription key",
  api_key: "API key",
  username: "Username",
  sender_id: "Sender ID",
  client_id: "Client ID",
  client_secret: "Client secret",
  disbursement_pin: "Payout PIN",
};

/** "Username: use your live app's username, not sandbox." rather than "validation failed". */
function describe(err: unknown) {
  if (err instanceof ApiRequestError && err.details.length > 0) {
    return err.details.map((d) => `${fieldLabel[d.field] ?? d.field}: ${d.message}.`).join(" ");
  }
  return err instanceof Error ? err.message : "The credentials couldn't be saved.";
}

function CredentialsDialog({
  connection,
  open,
  onOpenChange,
  onSaved,
}: {
  connection: Connection;
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onSaved: () => Promise<unknown>;
}) {
  const { provider, environment } = path(connection);
  const stored = connection.source === "control";
  const [form, setForm] = useState<Form>(() => initial(connection));
  const [error, setError] = useState<string | null>(null);
  const set =
    (k: Exclude<keyof Form, "message_signing">) => (e: React.ChangeEvent<HTMLInputElement>) =>
      setForm((f) => ({ ...f, [k]: e.target.value }));
  const save = useMutation({
    mutationFn: async () => {
      const opt = (v: string) => v.trim() || undefined;
      const body =
        provider === "airtel_money_ug"
          ? {
              client_id: opt(form.client_id),
              client_secret: opt(form.client_secret),
              disbursement_pin: opt(form.disbursement_pin),
              message_signing: form.message_signing,
            }
          : isMtn(provider)
            ? {
                api_user: opt(form.api_user),
                target_environment: opt(form.target_environment),
                callback_url: opt(form.callback_url),
                subscription_key: opt(form.subscription_key),
                api_key: opt(form.api_key),
              }
            : {
                username: opt(form.username),
                sender_id: opt(form.sender_id),
                api_key: opt(form.api_key),
              };
      return unwrap(
        await browserApi.PUT("/v1/admin/providers/{provider}/{environment}/credentials", {
          params: { path: { provider, environment } },
          body,
        }),
      );
    },
  });
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      const result = await save.mutateAsync();
      await onSaved();
      onOpenChange(false);
      toast.success(
        result.changed.length === 0 ? "Nothing changed" : "Credentials saved and in use",
      );
    } catch (err) {
      setError(describe(err));
    }
  };
  const secretHint = stored
    ? "Stored encrypted and never shown. Leave empty to keep the current value."
    : "Stored encrypted and never shown again.";
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        if (o) setForm(initial(connection));
        setError(null);
        onOpenChange(o);
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            {names[provider]}: {envName[environment]} credentials
          </DialogTitle>
          <DialogDescription>
            Used for {envName[environment]} {usedFor[provider]} within seconds, in place of the
            environment file. Changes are recorded in the audit log, without values.
          </DialogDescription>
        </DialogHeader>
        <form onSubmit={submit} noValidate>
          <FieldGroup>
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            {environment === "live" ? (
              <Alert>
                <AlertDescription>
                  Live credentials move real money or send real messages.
                </AlertDescription>
              </Alert>
            ) : null}
            {provider === "airtel_money_ug" ? (
              <>
                <Field>
                  <FieldLabel htmlFor="cred-client-id">Client ID</FieldLabel>
                  <Input
                    id="cred-client-id"
                    type="password"
                    value={form.client_id}
                    onChange={set("client_id")}
                    placeholder={stored ? "Unchanged" : ""}
                    autoComplete="new-password"
                  />
                  <FieldDescription>
                    From developers.airtel.ug → your app → Keys. {secretHint}
                  </FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="cred-client-secret">Client secret</FieldLabel>
                  <Input
                    id="cred-client-secret"
                    type="password"
                    value={form.client_secret}
                    onChange={set("client_secret")}
                    placeholder={stored ? "Unchanged" : ""}
                    autoComplete="new-password"
                  />
                  <FieldDescription>{secretHint}</FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="cred-pin">Payout PIN (optional)</FieldLabel>
                  <Input
                    id="cred-pin"
                    type="password"
                    inputMode="numeric"
                    maxLength={4}
                    value={form.disbursement_pin}
                    onChange={set("disbursement_pin")}
                    placeholder={stored ? "Unchanged" : ""}
                    autoComplete="new-password"
                  />
                  <FieldDescription>
                    The disbursement wallet&apos;s 4-digit PIN, needed only to send money.{" "}
                    {secretHint}
                  </FieldDescription>
                </Field>
                <Field>
                  <FieldLabel>Message signing</FieldLabel>
                  <OptionSelect
                    value={form.message_signing ? "on" : "off"}
                    onValueChange={(v) => setForm((f) => ({ ...f, message_signing: v === "on" }))}
                    options={[
                      { value: "off", label: "Off" },
                      { value: "on", label: "On" },
                    ]}
                  />
                  <FieldDescription>
                    Must match the message signing switch in the Airtel app&apos;s security
                    settings.
                  </FieldDescription>
                </Field>
              </>
            ) : isMtn(provider) ? (
              <>
                <Field>
                  <FieldLabel htmlFor="cred-user">API user</FieldLabel>
                  <Input
                    id="cred-user"
                    value={form.api_user}
                    onChange={set("api_user")}
                    autoComplete="off"
                    className="font-mono"
                  />
                </Field>
                <Field>
                  <FieldLabel htmlFor="cred-target">Target environment</FieldLabel>
                  <Input
                    id="cred-target"
                    value={form.target_environment}
                    onChange={set("target_environment")}
                    readOnly={environment === "sandbox"}
                    placeholder="mtnuganda"
                    autoComplete="off"
                  />
                  <FieldDescription>
                    {environment === "sandbox"
                      ? "Always sandbox for test credentials."
                      : "The market name MTN gave you, e.g. mtnuganda."}
                  </FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="cred-sub">Subscription key</FieldLabel>
                  <Input
                    id="cred-sub"
                    type="password"
                    value={form.subscription_key}
                    onChange={set("subscription_key")}
                    placeholder={stored ? "Unchanged" : ""}
                    autoComplete="new-password"
                  />
                  <FieldDescription>
                    {provider === "mtn_momo_ug" ? "Collection" : "Disbursement"} product key.{" "}
                    {secretHint}
                  </FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="cred-key">API key</FieldLabel>
                  <Input
                    id="cred-key"
                    type="password"
                    value={form.api_key}
                    onChange={set("api_key")}
                    placeholder={stored ? "Unchanged" : ""}
                    autoComplete="new-password"
                  />
                  <FieldDescription>{secretHint}</FieldDescription>
                </Field>
                {provider === "mtn_momo_ug" ? (
                  <Field>
                    <FieldLabel htmlFor="cred-callback">Callback URL (optional)</FieldLabel>
                    <Input
                      id="cred-callback"
                      type="url"
                      value={form.callback_url}
                      onChange={set("callback_url")}
                      placeholder="https://api.example.com/v1/providers/mtn_momo_ug/callback"
                      autoComplete="off"
                    />
                    <FieldDescription>
                      Optional: Kivanta confirms every payment by asking MTN.
                    </FieldDescription>
                  </Field>
                ) : null}
              </>
            ) : (
              <>
                <Field>
                  <FieldLabel htmlFor="cred-username">Username</FieldLabel>
                  <Input
                    id="cred-username"
                    value={form.username}
                    onChange={set("username")}
                    readOnly={environment === "sandbox"}
                    autoComplete="off"
                  />
                  <FieldDescription>
                    {environment === "sandbox"
                      ? "Always sandbox for test credentials."
                      : "Your live Africa's Talking app username."}
                  </FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="cred-key">API key</FieldLabel>
                  <Input
                    id="cred-key"
                    type="password"
                    value={form.api_key}
                    onChange={set("api_key")}
                    placeholder={stored ? "Unchanged" : ""}
                    autoComplete="new-password"
                  />
                  <FieldDescription>{secretHint}</FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="cred-sender">Sender ID (optional)</FieldLabel>
                  <Input
                    id="cred-sender"
                    value={form.sender_id}
                    onChange={set("sender_id")}
                    maxLength={11}
                    autoComplete="off"
                  />
                  <FieldDescription>
                    Registered with Africa&apos;s Talking; up to 11 letters or digits. Empty uses
                    the account default.
                  </FieldDescription>
                </Field>
              </>
            )}
          </FieldGroup>
          <DialogFooter className="mt-6">
            <Button variant="outline" type="button" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" disabled={save.isPending}>
              {save.isPending ? <Spinner data-icon="inline-start" /> : null}
              Save credentials
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
