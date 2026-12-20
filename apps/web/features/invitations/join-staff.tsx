"use client";

import { ApiRequestError, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery } from "@tanstack/react-query";
import type { Route } from "next";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { browserApi } from "@/lib/api/browser";
import { formatDate } from "@/lib/format";
import { postJson } from "@/lib/http";

const roleName: Record<string, string> = {
  platform_super_admin: "Super admin",
  platform_support: "Support",
};

/**
 * The invitee's side of a staff invitation: create an account (name and
 * password) or, with an existing account, sign in and accept. Control then
 * asks for two-factor sign-in.
 */
export function JoinStaff({
  token,
  signedInEmail,
}: {
  token: string | null;
  signedInEmail: string | null;
}) {
  const router = useRouter();
  const preview = useQuery({
    queryKey: ["staff-invitation", token],
    enabled: Boolean(token),
    retry: false,
    queryFn: async () =>
      unwrap(
        await browserApi.POST("/v1/staff-invitations/preview", { body: { token: token ?? "" } }),
      ),
  });
  const accept = useMutation({
    mutationFn: async () => {
      const r = await browserApi.POST("/v1/staff-invitations/accept", {
        body: { token: token ?? "" },
      });
      if (!r.response.ok) throw ApiRequestError.from(r.response.status, r.error);
    },
    onSuccess: () => {
      router.replace("/admin");
      router.refresh();
    },
  });

  if (
    !token ||
    (preview.isError && preview.error instanceof ApiRequestError && preview.error.status === 404)
  )
    return (
      <Alert variant="destructive">
        <AlertTitle>This invitation link isn&apos;t valid</AlertTitle>
        <AlertDescription>
          It may have been replaced by a newer email. Ask the person who invited you to send it
          again.
        </AlertDescription>
      </Alert>
    );
  if (preview.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{preview.error.message}</AlertDescription>
      </Alert>
    );
  if (!preview.data) return <Skeleton className="h-48" />;
  const inv = preview.data;
  const here = `/invitations/staff?token=${encodeURIComponent(token)}`;

  const details = (
    <dl className="grid gap-2 rounded-lg border border-border p-4 text-ui">
      <Row label="Invited by" value={inv.invited_by_name} />
      <Row label="Your role" value={roleName[inv.role] ?? inv.role} />
      <Row label="Email" value={inv.email} />
      {inv.state === "pending" ? (
        <Row label="Valid until" value={formatDate(inv.expires_at)} />
      ) : null}
    </dl>
  );

  if (inv.state !== "pending")
    return (
      <div className="grid gap-4">
        {details}
        <Alert>
          <AlertTitle>
            {
              {
                accepted: "This invitation has already been used.",
                revoked: "This invitation was cancelled.",
                expired: "This invitation has expired.",
              }[inv.state]
            }
          </AlertTitle>
          <AlertDescription>
            {inv.state === "accepted"
              ? "Sign in to open Kivanta Control."
              : `Ask ${inv.invited_by_name} to send you a new invitation.`}
          </AlertDescription>
        </Alert>
        {inv.state === "accepted" ? (
          <Button size="lg" render={<Link href="/auth/login?next=/admin" />} nativeButton={false}>
            Sign in
          </Button>
        ) : null}
      </div>
    );

  if (!inv.account_exists) return <NewAccount token={token} email={inv.email} details={details} />;

  if (signedInEmail !== inv.email) {
    const signIn = async () => {
      if (signedInEmail) await fetch("/api/auth/logout", { method: "POST" });
      router.replace(`/auth/login?next=${encodeURIComponent(here)}` as Route);
      router.refresh();
    };
    return (
      <div className="grid gap-4">
        {details}
        <p className="text-ui text-muted-foreground">
          {inv.email} already has a Kivanta account. Sign in with it to accept.
          {signedInEmail ? ` You're signed in as ${signedInEmail}.` : ""}
        </p>
        <Button size="lg" onClick={signIn}>
          {signedInEmail ? "Sign out and sign in as " + inv.email : "Sign in to accept"}
        </Button>
      </div>
    );
  }

  return (
    <div className="grid gap-4">
      {details}
      {accept.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{accept.error.message}</AlertDescription>
        </Alert>
      ) : null}
      <Button size="lg" onClick={() => accept.mutate()} disabled={accept.isPending}>
        {accept.isPending ? <Spinner data-icon="inline-start" /> : null}
        Join the Kivanta team
      </Button>
    </div>
  );
}

function NewAccount({
  token,
  email,
  details,
}: {
  token: string;
  email: string;
  details: React.ReactNode;
}) {
  const router = useRouter();
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [formError, setFormError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    const next: Record<string, string> = {};
    if (!name.trim()) next.full_name = "Enter your full name";
    if (password.length < 12) next.password = "Use at least 12 characters";
    if (confirm !== password) next.confirm = "The passwords don't match";
    setErrors(next);
    setFormError(null);
    if (Object.keys(next).length > 0) return;
    setBusy(true);
    try {
      await postJson("/api/auth/staff-join", { token, full_name: name.trim(), password });
      router.replace("/admin");
      router.refresh();
    } catch (err) {
      setBusy(false);
      if (err instanceof ApiRequestError && err.details.length > 0) {
        setErrors(Object.fromEntries(err.details.map((d) => [d.field, d.message])));
      } else setFormError(err instanceof Error ? err.message : "Something went wrong. Try again.");
    }
  };

  return (
    <form onSubmit={submit} noValidate>
      <FieldGroup>
        {details}
        {formError ? (
          <Alert variant="destructive">
            <AlertDescription>{formError}</AlertDescription>
          </Alert>
        ) : null}
        <Field>
          <FieldLabel htmlFor="staff-email">Email</FieldLabel>
          <Input id="staff-email" value={email} readOnly disabled />
        </Field>
        <Field data-invalid={!!errors.full_name || undefined}>
          <FieldLabel htmlFor="staff-name">Full name</FieldLabel>
          <Input
            id="staff-name"
            autoComplete="name"
            value={name}
            onChange={(e) => setName(e.target.value)}
            aria-invalid={!!errors.full_name || undefined}
          />
          <FieldError errors={[errors.full_name ? { message: errors.full_name } : undefined]} />
        </Field>
        <Field data-invalid={!!errors.password || undefined}>
          <FieldLabel htmlFor="staff-password">Password</FieldLabel>
          <Input
            id="staff-password"
            type="password"
            autoComplete="new-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            aria-invalid={!!errors.password || undefined}
          />
          <FieldDescription>At least 12 characters.</FieldDescription>
          <FieldError errors={[errors.password ? { message: errors.password } : undefined]} />
        </Field>
        <Field data-invalid={!!errors.confirm || undefined}>
          <FieldLabel htmlFor="staff-confirm">Confirm password</FieldLabel>
          <Input
            id="staff-confirm"
            type="password"
            autoComplete="new-password"
            value={confirm}
            onChange={(e) => setConfirm(e.target.value)}
            aria-invalid={!!errors.confirm || undefined}
          />
          <FieldError errors={[errors.confirm ? { message: errors.confirm } : undefined]} />
        </Field>
        <p className="text-caption text-muted-foreground">
          Next, you&apos;ll set up two-factor sign-in with an authenticator app on your phone.
        </p>
        <Button type="submit" size="lg" disabled={busy} className="w-full">
          {busy ? <Spinner data-icon="inline-start" /> : null}
          Create account and continue
        </Button>
      </FieldGroup>
    </form>
  );
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between gap-4">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="text-right font-medium break-all">{value}</dd>
    </div>
  );
}
