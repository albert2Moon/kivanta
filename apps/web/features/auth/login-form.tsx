"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ApiRequestError } from "@kivanta/api-client";
import { Button, Callout, Field, Input } from "@kivanta/ui";
import type { Route } from "next";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useState } from "react";
import { useForm } from "react-hook-form";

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

  const onSubmit = form.handleSubmit(async (values) => {
    setFormError(null);
    try {
      await postJson("/api/auth/login", values);
      router.replace(safeNextPath(params.get("next")) as Route);
      router.refresh();
    } catch (error) {
      if (error instanceof ApiRequestError && error.status === 401) {
        setFormError("Incorrect email or password.");
      } else if (error instanceof ApiRequestError && error.status === 429) {
        setFormError("Too many sign-in attempts. Wait a minute and try again.");
      } else {
        setFormError(error instanceof Error ? error.message : "Sign-in failed.");
      }
    }
  });

  return (
    <form onSubmit={onSubmit} noValidate className="grid gap-4">
      {formError ? <Callout tone="destructive">{formError}</Callout> : null}
      <Field label="Email" htmlFor="email" error={errors.email?.message}>
        <Input
          id="email"
          type="email"
          autoComplete="email"
          aria-invalid={!!errors.email}
          {...form.register("email")}
        />
      </Field>
      <Field label="Password" htmlFor="password" error={errors.password?.message}>
        <Input
          id="password"
          type="password"
          autoComplete="current-password"
          aria-invalid={!!errors.password}
          {...form.register("password")}
        />
      </Field>
      <div className="-mt-1 text-right">
        <Link
          href="/auth/forgot-password"
          className="text-ui text-primary underline-offset-4 hover:underline"
        >
          Forgot password?
        </Link>
      </div>
      <Button type="submit" loading={isSubmitting} className="w-full">
        Sign in
      </Button>
    </form>
  );
}
