"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ApiRequestError } from "@kivanta/api-client";
import type { Route } from "next";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { loginSchema, type LoginValues } from "@/features/auth/schemas";
import { postJson, safeNextPath } from "@/lib/http";

export function LoginForm() {
  const router = useRouter();
  const params = useSearchParams();
  const [formError, setFormError] = useState<string | null>(null);
  const form = useForm<LoginValues>({
    resolver: zodResolver(loginSchema),
    defaultValues: { email: "", password: "" },
  });
  const { errors, isSubmitting } = form.formState;
  const [needsCode, setNeedsCode] = useState(false);
  const done = () => {
    router.replace(safeNextPath(params.get("next"), "/dashboard") as Route);
    router.refresh();
  };

  if (needsCode) return <CodeStep onDone={done} onRestart={() => setNeedsCode(false)} />;

  const onSubmit = form.handleSubmit(async (values) => {
    setFormError(null);
    try {
      const result = await postJson<{ data: { mfa_required?: boolean } }>(
        "/api/auth/login",
        values,
      );
      if (result.data.mfa_required) {
        setNeedsCode(true);
        return;
      }
      done();
    } catch (error) {
      if (error instanceof ApiRequestError && error.status === 401)
        setFormError("That email and password don't match an account.");
      else if (error instanceof ApiRequestError && error.status === 429)
        setFormError("Too many sign-in attempts. Wait a minute and try again.");
      else setFormError(error instanceof Error ? error.message : "Sign-in failed. Try again.");
    }
  });

  return (
    <form onSubmit={onSubmit} noValidate>
      <FieldGroup>
        {formError ? (
          <Alert variant="destructive">
            <AlertDescription>{formError}</AlertDescription>
          </Alert>
        ) : null}
        <Field data-invalid={!!errors.email || undefined}>
          <FieldLabel htmlFor="email">Email</FieldLabel>
          <Input
            id="email"
            type="email"
            autoComplete="email"
            aria-invalid={!!errors.email || undefined}
            {...form.register("email")}
          />
          <FieldError errors={[errors.email]} />
        </Field>
        <Field data-invalid={!!errors.password || undefined}>
          <div className="flex items-center justify-between">
            <FieldLabel htmlFor="password">Password</FieldLabel>
            <Link
              href="/auth/forgot-password"
              className="text-ui text-primary underline-offset-4 hover:underline"
            >
              Forgot password?
            </Link>
          </div>
          <Input
            id="password"
            type="password"
            autoComplete="current-password"
            aria-invalid={!!errors.password || undefined}
            {...form.register("password")}
          />
          <FieldError errors={[errors.password]} />
        </Field>
        <Button type="submit" size="lg" disabled={isSubmitting} className="w-full">
          {isSubmitting ? <Spinner data-icon="inline-start" /> : null}
          Sign in
        </Button>
      </FieldGroup>
    </form>
  );
}

/** Second step for accounts with two-factor sign-in. */
function CodeStep({ onDone, onRestart }: { onDone: () => void; onRestart: () => void }) {
  const [code, setCode] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await postJson("/api/auth/login/mfa", { code });
      onDone();
    } catch (err) {
      setBusy(false);
      if (err instanceof ApiRequestError && err.status === 409) {
        onRestart();
        return;
      }
      if (err instanceof ApiRequestError && err.status === 429)
        setError("Too many attempts. Wait a minute and try again.");
      else
        setError(
          err instanceof ApiRequestError && err.status === 422
            ? "That code isn't right. Use the current code from your app, or a recovery code."
            : err instanceof Error
              ? err.message
              : "Sign-in failed. Try again.",
        );
    }
  };
  return (
    <form onSubmit={submit} noValidate>
      <FieldGroup>
        {error ? (
          <Alert variant="destructive">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <Field>
          <FieldLabel htmlFor="mfa-code">Authentication code</FieldLabel>
          <Input
            id="mfa-code"
            autoFocus
            autoComplete="one-time-code"
            inputMode="text"
            value={code}
            onChange={(e) => setCode(e.target.value)}
            placeholder="123456"
          />
          <FieldDescription>
            Enter the 6-digit code from your authenticator app. Lost your phone? Enter one of your
            recovery codes instead.
          </FieldDescription>
        </Field>
        <Button type="submit" size="lg" disabled={busy || !code.trim()} className="w-full">
          {busy ? <Spinner data-icon="inline-start" /> : null}
          Verify and sign in
        </Button>
        <Button type="button" variant="ghost" onClick={onRestart}>
          Use a different account
        </Button>
      </FieldGroup>
    </form>
  );
}
