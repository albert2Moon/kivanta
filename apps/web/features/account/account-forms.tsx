"use client";

import { ApiRequestError, type SessionSummary, type User, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { StatusText } from "@/components/kivanta/status-text";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { MfaSetup } from "@/features/account/mfa-setup";
import { browserApi } from "@/lib/api/browser";
import { formatDateTime } from "@/lib/format";

function sentence(message: string) {
  return message.charAt(0).toUpperCase() + message.slice(1) + (message.endsWith(".") ? "" : ".");
}

function fieldErrors(err: unknown): Record<string, string> {
  return err instanceof ApiRequestError
    ? Object.fromEntries(err.details.map((d) => [d.field, sentence(d.message)]))
    : {};
}

function errorText(err: unknown, fallback: string) {
  if (err instanceof ApiRequestError && err.details.length) return "Check the highlighted fields.";
  return err instanceof Error ? err.message : fallback;
}

/** Name and phone number. The sign-in email has its own card. */
export function AccountProfileForm({ user }: { user: User }) {
  const router = useRouter();
  const [name, setName] = useState(user.full_name);
  const [phone, setPhone] = useState(user.phone ?? "");
  const save = useMutation({
    mutationFn: async () =>
      unwrap(await browserApi.PATCH("/v1/me", { body: { full_name: name, phone } })),
    onSuccess: () => {
      toast.success("Profile saved");
      router.refresh();
    },
  });
  const errors = fieldErrors(save.error);
  const changed = name.trim() !== user.full_name || phone.trim() !== (user.phone ?? "");

  return (
    <Card>
      <CardHeader>
        <CardTitle>Profile</CardTitle>
        <CardDescription>How you appear to your team and to Kivanta support.</CardDescription>
      </CardHeader>
      <CardContent>
        <form
          noValidate
          onSubmit={(e) => {
            e.preventDefault();
            save.mutate();
          }}
        >
          <FieldGroup>
            {save.isError ? (
              <Alert variant="destructive">
                <AlertDescription>
                  {errorText(save.error, "Your profile couldn't be saved.")}
                </AlertDescription>
              </Alert>
            ) : null}
            <Field data-invalid={errors.full_name ? true : undefined}>
              <FieldLabel htmlFor="account-name">Full name</FieldLabel>
              <Input
                id="account-name"
                autoComplete="name"
                value={name}
                onChange={(e) => setName(e.target.value)}
                aria-invalid={errors.full_name ? true : undefined}
              />
              {errors.full_name ? <FieldError>{errors.full_name}</FieldError> : null}
            </Field>
            <Field data-invalid={errors.phone ? true : undefined}>
              <FieldLabel htmlFor="account-phone">Phone number (optional)</FieldLabel>
              <Input
                id="account-phone"
                type="tel"
                autoComplete="tel"
                value={phone}
                onChange={(e) => setPhone(e.target.value)}
                placeholder="+256 772 123456"
                aria-invalid={errors.phone ? true : undefined}
              />
              {errors.phone ? <FieldError>{errors.phone}</FieldError> : null}
            </Field>
            <div>
              <Button type="submit" disabled={save.isPending || !changed}>
                {save.isPending ? <Spinner data-icon="inline-start" /> : null}
                Save profile
              </Button>
            </div>
          </FieldGroup>
        </form>
      </CardContent>
    </Card>
  );
}

const emailChangeKey = ["me", "email-change"] as const;

/**
 * Change the sign-in email. Both the current and the new address must
 * confirm by email within 24 hours before it changes.
 */
export function ChangeEmailCard({ email }: { email: string }) {
  const queryClient = useQueryClient();
  const pending = useQuery({
    queryKey: emailChangeKey,
    queryFn: async () => unwrap(await browserApi.GET("/v1/me/email-change")),
  });
  const [open, setOpen] = useState(false);
  const [newEmail, setNewEmail] = useState("");
  const [password, setPassword] = useState("");
  const refresh = () => void queryClient.invalidateQueries({ queryKey: emailChangeKey });
  const request = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/me/email-change", {
          body: { new_email: newEmail, password },
        }),
      ),
    onSuccess: () => {
      setOpen(false);
      setNewEmail("");
      setPassword("");
      toast.success("Check both inboxes to confirm the change");
      refresh();
    },
  });
  const cancel = useMutation({
    mutationFn: async () => unwrap(await browserApi.DELETE("/v1/me/email-change")),
    onSuccess: () => {
      toast.success("Email change cancelled");
      refresh();
    },
    onError: (e) => toast.error(e.message),
  });
  const errors = fieldErrors(request.error);
  const change = pending.data;

  return (
    <Card>
      <CardHeader>
        <CardTitle>Sign-in email</CardTitle>
        <CardDescription>
          You sign in with <span className="font-medium text-foreground">{email}</span>. Kivanta
          also sends your security and billing emails here.
        </CardDescription>
        {!open && !change ? (
          <CardAction>
            <Button variant="outline" onClick={() => setOpen(true)}>
              Change email
            </Button>
          </CardAction>
        ) : null}
      </CardHeader>
      <CardContent className="grid gap-4">
        {change ? (
          <Alert>
            <AlertTitle>Changing to {change.new_email}</AlertTitle>
            <AlertDescription className="grid gap-3">
              <span>
                Both addresses need to confirm by {formatDateTime(change.expires_at)}. We sent a
                link to each.
              </span>
              <ul className="grid gap-1">
                <li>
                  <StatusText tone={change.old_confirmed ? "on" : "off"}>
                    {email}: {change.old_confirmed ? "confirmed" : "waiting"}
                  </StatusText>
                </li>
                <li>
                  <StatusText tone={change.new_confirmed ? "on" : "off"}>
                    {change.new_email}: {change.new_confirmed ? "confirmed" : "waiting"}
                  </StatusText>
                </li>
              </ul>
              <span className="flex flex-wrap gap-2">
                <Button
                  size="sm"
                  variant="outline"
                  disabled={cancel.isPending}
                  onClick={() => cancel.mutate()}
                >
                  Cancel change
                </Button>
                <Button size="sm" variant="ghost" onClick={() => setOpen(true)}>
                  Use a different address
                </Button>
              </span>
            </AlertDescription>
          </Alert>
        ) : null}
        {open ? (
          <form
            noValidate
            onSubmit={(e) => {
              e.preventDefault();
              request.mutate();
            }}
          >
            <FieldGroup>
              {request.isError ? (
                <Alert variant="destructive">
                  <AlertDescription>
                    {errorText(request.error, "The change couldn't be started.")}
                  </AlertDescription>
                </Alert>
              ) : null}
              <Field data-invalid={errors.new_email ? true : undefined}>
                <FieldLabel htmlFor="email-new">New email</FieldLabel>
                <Input
                  id="email-new"
                  type="email"
                  autoComplete="email"
                  value={newEmail}
                  onChange={(e) => setNewEmail(e.target.value)}
                  aria-invalid={errors.new_email ? true : undefined}
                />
                {errors.new_email ? <FieldError>{errors.new_email}</FieldError> : null}
              </Field>
              <Field data-invalid={errors.password ? true : undefined}>
                <FieldLabel htmlFor="email-password">Password</FieldLabel>
                <Input
                  id="email-password"
                  type="password"
                  autoComplete="current-password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  aria-invalid={errors.password ? true : undefined}
                />
                <FieldDescription>
                  We&apos;ll email a confirmation link to {email} and to the new address. It changes
                  once both are confirmed.
                </FieldDescription>
                {errors.password ? <FieldError>{errors.password}</FieldError> : null}
              </Field>
              <div className="flex flex-wrap gap-2">
                <Button type="submit" disabled={request.isPending || !newEmail || !password}>
                  {request.isPending ? <Spinner data-icon="inline-start" /> : null}
                  Send confirmation links
                </Button>
                <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
                  Cancel
                </Button>
              </div>
            </FieldGroup>
          </form>
        ) : null}
      </CardContent>
    </Card>
  );
}

/** Change the password while signed in. Signs out every other session. */
export function ChangePasswordForm() {
  const queryClient = useQueryClient();
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [confirm, setConfirm] = useState("");
  const [mismatch, setMismatch] = useState(false);
  const change = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/me/password", {
          body: { current_password: current, new_password: next },
        }),
      ),
    onSuccess: (data) => {
      setCurrent("");
      setNext("");
      setConfirm("");
      const n = data.other_sessions_signed_out;
      toast.success(
        n > 0
          ? `Password changed. ${n} other ${n === 1 ? "session was" : "sessions were"} signed out.`
          : "Password changed",
      );
      void queryClient.invalidateQueries({ queryKey: sessionsKey });
    },
  });
  const errors = fieldErrors(change.error);

  return (
    <Card>
      <CardHeader>
        <CardTitle>Password</CardTitle>
        <CardDescription>
          At least 12 characters. Changing it signs you out on your other devices.
        </CardDescription>
      </CardHeader>
      <CardContent>
        <form
          noValidate
          onSubmit={(e) => {
            e.preventDefault();
            if (next !== confirm) {
              setMismatch(true);
              return;
            }
            change.mutate();
          }}
        >
          <FieldGroup>
            {change.isError ? (
              <Alert variant="destructive">
                <AlertDescription>
                  {errorText(change.error, "Your password couldn't be changed.")}
                </AlertDescription>
              </Alert>
            ) : null}
            <Field data-invalid={errors.current_password ? true : undefined}>
              <FieldLabel htmlFor="password-current">Current password</FieldLabel>
              <Input
                id="password-current"
                type="password"
                autoComplete="current-password"
                value={current}
                onChange={(e) => setCurrent(e.target.value)}
                aria-invalid={errors.current_password ? true : undefined}
              />
              {errors.current_password ? <FieldError>{errors.current_password}</FieldError> : null}
            </Field>
            <Field data-invalid={errors.new_password ? true : undefined}>
              <FieldLabel htmlFor="password-new">New password</FieldLabel>
              <Input
                id="password-new"
                type="password"
                autoComplete="new-password"
                value={next}
                onChange={(e) => setNext(e.target.value)}
                aria-invalid={errors.new_password ? true : undefined}
              />
              {errors.new_password ? <FieldError>{errors.new_password}</FieldError> : null}
            </Field>
            <Field data-invalid={mismatch ? true : undefined}>
              <FieldLabel htmlFor="password-confirm">Confirm new password</FieldLabel>
              <Input
                id="password-confirm"
                type="password"
                autoComplete="new-password"
                value={confirm}
                onChange={(e) => {
                  setConfirm(e.target.value);
                  setMismatch(false);
                }}
                onBlur={() => setMismatch(confirm.length > 0 && confirm !== next)}
                aria-invalid={mismatch ? true : undefined}
              />
              {mismatch ? <FieldError>The two new passwords don&apos;t match.</FieldError> : null}
            </Field>
            <div>
              <Button type="submit" disabled={change.isPending || !current || !next || !confirm}>
                {change.isPending ? <Spinner data-icon="inline-start" /> : null}
                Change password
              </Button>
            </div>
          </FieldGroup>
        </form>
      </CardContent>
    </Card>
  );
}

const mfaKey = ["me", "mfa"] as const;

/**
 * Two-factor sign-in: recommended for every account, required only for
 * Kivanta Control staff (`required`), who therefore can't turn it off here.
 */
export function TwoFactorCard({ required }: { required: boolean }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const status = useQuery({
    queryKey: mfaKey,
    queryFn: async () => unwrap(await browserApi.GET("/v1/me/mfa")),
  });
  const [mode, setMode] = useState<"idle" | "codes" | "disable">("idle");
  const [code, setCode] = useState("");
  const [password, setPassword] = useState("");
  const [codes, setCodes] = useState<string[] | null>(null);

  const reset = () => {
    setMode("idle");
    setCode("");
    setPassword("");
  };
  const regenerate = useMutation({
    mutationFn: async () =>
      unwrap(await browserApi.POST("/v1/me/mfa/recovery-codes", { body: { code: code.trim() } })),
    onSuccess: (data) => {
      setCodes(data.recovery_codes);
      reset();
      void queryClient.invalidateQueries({ queryKey: mfaKey });
    },
  });
  const disable = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/me/mfa/disable", {
          body: { code: code.trim(), password },
        }),
      ),
    onSuccess: () => {
      reset();
      toast.success("Two-factor sign-in is off");
      void queryClient.invalidateQueries({ queryKey: mfaKey });
      router.refresh();
    },
  });

  if (status.isPending)
    return (
      <Card>
        <CardHeader>
          <CardTitle>Two-factor sign-in</CardTitle>
        </CardHeader>
        <CardContent>
          <Skeleton className="h-10 w-full" />
        </CardContent>
      </Card>
    );
  if (status.isError)
    return (
      <Alert variant="destructive">
        <AlertTitle>Two-factor status couldn&apos;t load</AlertTitle>
        <AlertDescription>{status.error.message}</AlertDescription>
      </Alert>
    );
  if (!status.data.enabled) return <MfaSetupCard required={required} />;

  const busy = regenerate.isPending || disable.isPending;
  const failed = regenerate.error ?? disable.error;

  return (
    <Card>
      <CardHeader>
        <CardTitle>Two-factor sign-in</CardTitle>
        <CardDescription>
          You sign in with your password and a code from your authenticator app.
          {status.data.enabled_at ? ` On since ${formatDateTime(status.data.enabled_at)}.` : null}
        </CardDescription>
        <CardAction>
          <StatusText tone="on">On</StatusText>
        </CardAction>
      </CardHeader>
      <CardContent className="grid gap-4">
        {codes ? (
          <Alert>
            <AlertTitle>Save your new recovery codes</AlertTitle>
            <AlertDescription className="grid gap-3">
              <span>Your old codes no longer work. These are shown only now.</span>
              <ul className="grid grid-cols-2 gap-2 font-mono text-code">
                {codes.map((c) => (
                  <li key={c}>{c}</li>
                ))}
              </ul>
              <div className="flex flex-wrap gap-2">
                <Button
                  variant="outline"
                  onClick={() => {
                    void navigator.clipboard.writeText(codes.join("\n"));
                    toast.success("Recovery codes copied");
                  }}
                >
                  Copy codes
                </Button>
                <Button onClick={() => setCodes(null)}>I&apos;ve saved them</Button>
              </div>
            </AlertDescription>
          </Alert>
        ) : null}

        <p className="text-ui text-muted-foreground">
          {status.data.recovery_codes_left} of 10 recovery codes left.
          {status.data.recovery_codes_left <= 3 ? " Make new ones before you run out." : null}
        </p>

        {mode === "idle" ? (
          <div className="flex flex-wrap gap-2">
            <Button variant="outline" onClick={() => setMode("codes")}>
              Make new recovery codes
            </Button>
            {required ? null : (
              <Button variant="outline" onClick={() => setMode("disable")}>
                Turn off two-factor
              </Button>
            )}
          </div>
        ) : (
          <form
            noValidate
            onSubmit={(e) => {
              e.preventDefault();
              if (mode === "codes") regenerate.mutate();
              else disable.mutate();
            }}
          >
            <FieldGroup>
              {failed ? (
                <Alert variant="destructive">
                  <AlertDescription>
                    {errorText(failed, "That didn't work. Try again.")}
                  </AlertDescription>
                </Alert>
              ) : null}
              {mode === "disable" ? (
                <>
                  <Alert>
                    <AlertTitle>Your account will be easier to break into</AlertTitle>
                    <AlertDescription>
                      Anyone with your password could then sign in and see your payments and
                      payouts.
                    </AlertDescription>
                  </Alert>
                  <Field>
                    <FieldLabel htmlFor="mfa-disable-password">Password</FieldLabel>
                    <Input
                      id="mfa-disable-password"
                      type="password"
                      autoComplete="current-password"
                      value={password}
                      onChange={(e) => setPassword(e.target.value)}
                    />
                  </Field>
                </>
              ) : null}
              <Field>
                <FieldLabel htmlFor="mfa-manage-code">Code from your authenticator app</FieldLabel>
                <Input
                  id="mfa-manage-code"
                  inputMode="numeric"
                  autoComplete="one-time-code"
                  maxLength={6}
                  value={code}
                  onChange={(e) => setCode(e.target.value)}
                  placeholder="123456"
                />
              </Field>
              <div className="flex flex-wrap gap-2">
                <Button
                  type="submit"
                  variant={mode === "disable" ? "destructive" : "default"}
                  disabled={busy || code.trim().length !== 6 || (mode === "disable" && !password)}
                >
                  {busy ? <Spinner data-icon="inline-start" /> : null}
                  {mode === "codes" ? "Make new codes" : "Turn off two-factor"}
                </Button>
                <Button type="button" variant="ghost" onClick={reset} disabled={busy}>
                  Cancel
                </Button>
              </div>
            </FieldGroup>
          </form>
        )}
      </CardContent>
    </Card>
  );
}

function MfaSetupCard({ required }: { required: boolean }) {
  return (
    <div className="grid gap-3">
      <div className="flex items-center gap-3">
        <h2 className="text-heading">Two-factor sign-in</h2>
        <StatusText tone="off">Off</StatusText>
      </div>
      <MfaSetup required={required} />
    </div>
  );
}

const sessionsKey = ["me", "sessions"] as const;

function deviceLabel(ua: string | null | undefined): string {
  if (!ua) return "Unknown device";
  const browser = /Edg\//.test(ua)
    ? "Edge"
    : /OPR\//.test(ua)
      ? "Opera"
      : /Chrome\//.test(ua)
        ? "Chrome"
        : /Firefox\//.test(ua)
          ? "Firefox"
          : /Safari\//.test(ua)
            ? "Safari"
            : null;
  const os = /Android/.test(ua)
    ? "Android"
    : /iPhone|iPad/.test(ua)
      ? "iOS"
      : /Windows/.test(ua)
        ? "Windows"
        : /Mac OS X/.test(ua)
          ? "macOS"
          : /Linux/.test(ua)
            ? "Linux"
            : null;
  if (browser && os) return `${browser} on ${os}`;
  return browser ?? os ?? "Unknown device";
}

/** Signed-in devices, with sign out for one or all others. */
export function SessionsCard() {
  const queryClient = useQueryClient();
  const sessions = useQuery({
    queryKey: sessionsKey,
    queryFn: async () => unwrap(await browserApi.GET("/v1/me/sessions")),
  });
  const refresh = () => void queryClient.invalidateQueries({ queryKey: sessionsKey });
  const revoke = useMutation({
    mutationFn: async (s: SessionSummary) =>
      unwrap(
        await browserApi.POST("/v1/me/sessions/{session_id}/revoke", {
          params: { path: { session_id: s.id } },
        }),
      ),
    onSuccess: () => {
      toast.success("Signed out that session");
      refresh();
    },
    onError: (e) => toast.error(e.message),
  });
  const revokeOthers = useMutation({
    mutationFn: async () => unwrap(await browserApi.POST("/v1/me/sessions/revoke-others")),
    onSuccess: (data) => {
      toast.success(
        `Signed out ${data.signed_out} other ${data.signed_out === 1 ? "session" : "sessions"}`,
      );
      refresh();
    },
    onError: (e) => toast.error(e.message),
  });
  const others = sessions.data?.filter((s) => !s.current).length ?? 0;

  return (
    <Card>
      <CardHeader>
        <CardTitle>Where you&apos;re signed in</CardTitle>
        <CardDescription>
          If you don&apos;t recognise a session, sign it out and change your password.
        </CardDescription>
        {others > 0 ? (
          <CardAction>
            <Button
              variant="outline"
              disabled={revokeOthers.isPending}
              onClick={() => revokeOthers.mutate()}
            >
              {revokeOthers.isPending ? <Spinner data-icon="inline-start" /> : null}
              Sign out all other sessions
            </Button>
          </CardAction>
        ) : null}
      </CardHeader>
      <CardContent>
        {sessions.isPending ? (
          <div className="grid gap-2">
            <Skeleton className="h-12 w-full" />
            <Skeleton className="h-12 w-full" />
          </div>
        ) : sessions.isError ? (
          <Alert variant="destructive">
            <AlertDescription>{sessions.error.message}</AlertDescription>
          </Alert>
        ) : (
          <ul className="divide-y divide-border">
            {sessions.data.map((s) => (
              <li key={s.id} className="flex flex-wrap items-center justify-between gap-3 py-3">
                <div className="min-w-0">
                  <p className="text-ui font-medium">
                    {deviceLabel(s.user_agent)}
                    {s.current ? (
                      <span className="ml-2 font-normal text-muted-foreground">· This device</span>
                    ) : null}
                  </p>
                  <p className="text-caption text-muted-foreground">
                    {s.ip_address ? `${s.ip_address} · ` : null}
                    Last active {formatDateTime(s.last_seen_at ?? s.created_at)}
                  </p>
                </div>
                {s.current ? null : (
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={revoke.isPending && revoke.variables?.id === s.id}
                    onClick={() => revoke.mutate(s)}
                  >
                    Sign out
                  </Button>
                )}
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}
