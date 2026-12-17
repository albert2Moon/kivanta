"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ApiRequestError } from "@kivanta/api-client";
import { CircleCheck } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { useForm } from "react-hook-form";
import type { z } from "zod";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { resetPasswordSchema } from "@/features/auth/schemas";
import { applyFieldErrors, postJson } from "@/lib/http";

type Values = z.infer<typeof resetPasswordSchema>;

export function ResetPasswordForm({ token }: { token: string | null }) {
  const [done, setDone] = useState(false);
  const [linkError, setLinkError] = useState<string | null>(null);
  const form = useForm<Values>({
    resolver: zodResolver(resetPasswordSchema),
    defaultValues: { password: "", confirm_password: "" },
  });
  const { errors, isSubmitting } = form.formState;

  if (!token) return <InvalidLink message="This page needs the link from your reset email." />;
  if (linkError) return <InvalidLink message={linkError} />;
  if (done) {
    return (
      <div className="grid gap-4">
        <Alert>
          <CircleCheck />
          <AlertTitle>Your password has been changed</AlertTitle>
          <AlertDescription>
            For your security, you&apos;ve been signed out on every device.
          </AlertDescription>
        </Alert>
        <Button size="lg" render={<Link href="/auth/login" />} nativeButton={false}>
          Sign in
        </Button>
      </div>
    );
  }

  const onSubmit = form.handleSubmit(async ({ password }) => {
    try {
      await postJson("/api/auth/password-reset/confirm", { token, password });
      setDone(true);
    } catch (error) {
      if (applyFieldErrors(error, form.setError)) return;
      if (error instanceof ApiRequestError && error.status === 409)
        setLinkError("This link is invalid or has expired.");
      else
        form.setError("password", {
          message: error instanceof Error ? error.message : "Your password couldn't be changed.",
        });
    }
  });

  return (
    <form onSubmit={onSubmit} noValidate>
      <FieldGroup>
        <Field data-invalid={!!errors.password || undefined}>
          <FieldLabel htmlFor="password">New password</FieldLabel>
          <Input
            id="password"
            type="password"
            autoComplete="new-password"
            aria-invalid={!!errors.password || undefined}
            {...form.register("password")}
          />
          {errors.password ? (
            <FieldError errors={[errors.password]} />
          ) : (
            <FieldDescription>At least 12 characters. A passphrase works well.</FieldDescription>
          )}
        </Field>
        <Field data-invalid={!!errors.confirm_password || undefined}>
          <FieldLabel htmlFor="confirm_password">Confirm new password</FieldLabel>
          <Input
            id="confirm_password"
            type="password"
            autoComplete="new-password"
            aria-invalid={!!errors.confirm_password || undefined}
            {...form.register("confirm_password")}
          />
          <FieldError errors={[errors.confirm_password]} />
        </Field>
        <Button type="submit" size="lg" disabled={isSubmitting} className="w-full">
          {isSubmitting ? <Spinner data-icon="inline-start" /> : null}
          Set new password
        </Button>
      </FieldGroup>
    </form>
  );
}

function InvalidLink({ message }: { message: string }) {
  return (
    <div className="grid gap-4">
      <Alert variant="destructive">
        <AlertTitle>{message}</AlertTitle>
        <AlertDescription>
          Reset links work for 1 hour and can be used once. Request a new one to continue.
        </AlertDescription>
      </Alert>
      <Button
        variant="outline"
        size="lg"
        render={<Link href="/auth/forgot-password" />}
        nativeButton={false}
      >
        Request a new link
      </Button>
    </div>
  );
}
