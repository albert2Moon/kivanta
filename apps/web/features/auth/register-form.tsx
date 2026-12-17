"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ApiRequestError } from "@kivanta/api-client";
import type { Route } from "next";
import { useRouter, useSearchParams } from "next/navigation";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { registerSchema, type RegisterValues } from "@/features/auth/schemas";
import { applyFieldErrors, postJson, safeNextPath } from "@/lib/http";

export function RegisterForm() {
  const router = useRouter();
  const params = useSearchParams();
  // Invitation links send people here with their invited email and a way back.
  const next = params.get("next");
  const [formError, setFormError] = useState<string | null>(null);
  const form = useForm<RegisterValues>({
    resolver: zodResolver(registerSchema),
    defaultValues: {
      full_name: "",
      email: params.get("email") ?? "",
      password: "",
      confirm_password: "",
    },
  });
  const { errors, isSubmitting } = form.formState;

  const onSubmit = form.handleSubmit(async ({ full_name, email, password }) => {
    setFormError(null);
    try {
      await postJson("/api/auth/register", { full_name, email, password });
      router.replace((next ? safeNextPath(next) : "/onboarding/account-type") as Route);
      router.refresh();
    } catch (error) {
      if (applyFieldErrors(error, form.setError)) return;
      if (error instanceof ApiRequestError && error.status === 409)
        form.setError("email", { message: "An account with this email already exists." });
      else
        setFormError(
          error instanceof Error ? error.message : "Your account couldn't be created. Try again.",
        );
    }
  });

  const field = (
    name: keyof RegisterValues,
    label: string,
    type: string,
    autoComplete: string,
    hint?: string,
  ) => (
    <Field data-invalid={!!errors[name] || undefined}>
      <FieldLabel htmlFor={name}>{label}</FieldLabel>
      <Input
        id={name}
        type={type}
        autoComplete={autoComplete}
        aria-invalid={!!errors[name] || undefined}
        {...form.register(name)}
      />
      {errors[name] ? (
        <FieldError errors={[errors[name]]} />
      ) : hint ? (
        <FieldDescription>{hint}</FieldDescription>
      ) : null}
    </Field>
  );

  return (
    <form onSubmit={onSubmit} noValidate>
      <FieldGroup>
        {formError ? (
          <Alert variant="destructive">
            <AlertDescription>{formError}</AlertDescription>
          </Alert>
        ) : null}
        {field("full_name", "Full name", "text", "name")}
        {field("email", "Work email", "email", "email")}
        {field(
          "password",
          "Password",
          "password",
          "new-password",
          "At least 12 characters. A passphrase works well.",
        )}
        {field("confirm_password", "Confirm password", "password", "new-password")}
        <Button type="submit" size="lg" disabled={isSubmitting} className="w-full">
          {isSubmitting ? <Spinner data-icon="inline-start" /> : null}
          Create account
        </Button>
        <FieldDescription>
          Next, you&apos;ll choose whether you&apos;re integrating as a developer or setting up a
          business.
        </FieldDescription>
      </FieldGroup>
    </form>
  );
}
