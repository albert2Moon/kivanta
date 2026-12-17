"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ApiRequestError } from "@kivanta/api-client";
import { MailCheck } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Field, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { emailOnlySchema } from "@/features/auth/schemas";
import { postJson } from "@/lib/http";

export function ForgotPasswordForm() {
  const [sentTo, setSentTo] = useState<string | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const form = useForm<{ email: string }>({
    resolver: zodResolver(emailOnlySchema),
    defaultValues: { email: "" },
  });
  const { errors, isSubmitting } = form.formState;

  const onSubmit = form.handleSubmit(async ({ email }) => {
    setFormError(null);
    try {
      await postJson("/api/auth/password-reset/request", { email });
      setSentTo(email);
    } catch (error) {
      setFormError(
        error instanceof ApiRequestError && error.status === 429
          ? "Too many requests. Wait a minute and try again."
          : error instanceof Error
            ? error.message
            : "The request couldn't be sent. Try again.",
      );
    }
  });

  if (sentTo) {
    // Same message whether or not an account exists, so accounts can't be discovered.
    return (
      <Alert>
        <MailCheck />
        <AlertTitle>Check your email</AlertTitle>
        <AlertDescription>
          If an account uses {sentTo}, we&apos;ve sent it a link to choose a new password. The link
          works for 1 hour.
        </AlertDescription>
      </Alert>
    );
  }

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
        <Button type="submit" size="lg" disabled={isSubmitting} className="w-full">
          {isSubmitting ? <Spinner data-icon="inline-start" /> : null}
          Send reset link
        </Button>
      </FieldGroup>
    </form>
  );
}
