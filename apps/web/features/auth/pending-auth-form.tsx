"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Button, Callout, Field, Input } from "@kivanta/ui";
import { Info } from "lucide-react";
import { useState } from "react";
import { type Resolver, useForm } from "react-hook-form";
import type { z } from "zod";

import { emailOnlySchema, otpSchema, resetPasswordSchema } from "@/features/auth/schemas";

/**
 * Forms whose backend flows (email delivery, reset tokens, OTP) are not built yet.
 * They validate input fully, then say honestly that the step is unavailable —
 * nothing is sent and nothing is pretended.
 */
type Variant = "forgot-password" | "reset-password" | "verify-otp";

const schemas = {
  "forgot-password": emailOnlySchema,
  "reset-password": resetPasswordSchema,
  "verify-otp": otpSchema,
};

const unavailableMessage: Record<Variant, string> = {
  "forgot-password":
    "Password reset emails are not available yet. Email delivery is being integrated; until then, contact the Kivanta team to regain access.",
  "reset-password": "Password reset links are not issued yet, so this form cannot be completed.",
  "verify-otp": "One-time codes are not sent yet. SMS delivery is being integrated.",
};

export function PendingAuthForm({ variant }: { variant: Variant }) {
  const [submitted, setSubmitted] = useState(false);
  const resolver = zodResolver(
    schemas[variant] as z.ZodType<Record<string, string>, Record<string, string>>,
  ) as unknown as Resolver<Record<string, string>>;
  const form = useForm<Record<string, string>>({ resolver });
  const { errors } = form.formState;
  const onSubmit = form.handleSubmit(() => setSubmitted(true));
  const fieldError = (name: string) => errors[name]?.message as string | undefined;

  return (
    <form onSubmit={onSubmit} noValidate className="grid gap-4">
      {submitted ? (
        <Callout tone="neutral" icon={<Info />} title="Not available yet">
          {unavailableMessage[variant]}
        </Callout>
      ) : null}
      {variant === "forgot-password" ? (
        <Field label="Email" htmlFor="email" error={fieldError("email")}>
          <Input
            id="email"
            type="email"
            autoComplete="email"
            aria-invalid={!!fieldError("email")}
            {...form.register("email")}
          />
        </Field>
      ) : null}
      {variant === "reset-password" ? (
        <>
          <Field label="New password" htmlFor="password" error={fieldError("password")}>
            <Input
              id="password"
              type="password"
              autoComplete="new-password"
              {...form.register("password")}
            />
          </Field>
          <Field
            label="Confirm new password"
            htmlFor="confirm_password"
            error={fieldError("confirm_password")}
          >
            <Input
              id="confirm_password"
              type="password"
              autoComplete="new-password"
              {...form.register("confirm_password")}
            />
          </Field>
        </>
      ) : null}
      {variant === "verify-otp" ? (
        <Field label="Verification code" htmlFor="code" error={fieldError("code")}>
          <Input
            id="code"
            inputMode="numeric"
            autoComplete="one-time-code"
            maxLength={6}
            className="font-mono"
            {...form.register("code")}
          />
        </Field>
      ) : null}
      <Button type="submit" className="w-full">
        {variant === "forgot-password"
          ? "Send reset link"
          : variant === "reset-password"
            ? "Set new password"
            : "Verify"}
      </Button>
    </form>
  );
}
