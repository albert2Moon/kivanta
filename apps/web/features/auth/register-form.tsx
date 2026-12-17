"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ApiRequestError } from "@kivanta/api-client";
import { Button, Callout, Field, Input } from "@kivanta/ui";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { registerSchema, type RegisterValues } from "@/features/auth/schemas";
import { applyFieldErrors, postJson } from "@/lib/http";

export function RegisterForm() {
  const router = useRouter();
  const [formError, setFormError] = useState<string | null>(null);
  const form = useForm<RegisterValues>({
    resolver: zodResolver(registerSchema),
    defaultValues: { full_name: "", email: "", password: "", confirm_password: "" },
  });
  const { errors, isSubmitting } = form.formState;

  const onSubmit = form.handleSubmit(async ({ full_name, email, password }) => {
    setFormError(null);
    try {
      await postJson("/api/auth/register", { full_name, email, password });
      router.replace("/onboarding/account-type");
      router.refresh();
    } catch (error) {
      if (applyFieldErrors(error, form.setError)) return;
      if (error instanceof ApiRequestError && error.status === 409) {
        form.setError("email", { message: "An account with this email already exists." });
      } else {
        setFormError(error instanceof Error ? error.message : "Registration failed.");
      }
    }
  });

  return (
    <form onSubmit={onSubmit} noValidate className="grid gap-4">
      {formError ? <Callout tone="destructive">{formError}</Callout> : null}
      <Field label="Full name" htmlFor="full_name" error={errors.full_name?.message}>
        <Input
          id="full_name"
          autoComplete="name"
          aria-invalid={!!errors.full_name}
          {...form.register("full_name")}
        />
      </Field>
      <Field label="Work email" htmlFor="email" error={errors.email?.message}>
        <Input
          id="email"
          type="email"
          autoComplete="email"
          aria-invalid={!!errors.email}
          {...form.register("email")}
        />
      </Field>
      <Field
        label="Password"
        htmlFor="password"
        hint="At least 12 characters. A passphrase works well."
        error={errors.password?.message}
      >
        <Input
          id="password"
          type="password"
          autoComplete="new-password"
          aria-invalid={!!errors.password}
          {...form.register("password")}
        />
      </Field>
      <Field
        label="Confirm password"
        htmlFor="confirm_password"
        error={errors.confirm_password?.message}
      >
        <Input
          id="confirm_password"
          type="password"
          autoComplete="new-password"
          aria-invalid={!!errors.confirm_password}
          {...form.register("confirm_password")}
        />
      </Field>
      <Button type="submit" loading={isSubmitting} className="w-full">
        Create account
      </Button>
      <p className="text-caption text-muted-foreground">
        You will choose whether you are integrating as a developer or registering a business in the
        next step.
      </p>
    </form>
  );
}
