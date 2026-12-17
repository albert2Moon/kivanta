"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useState } from "react";
import { type Resolver, useForm } from "react-hook-form";
import type { z } from "zod";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Field, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { emailOnlySchema, otpSchema, resetPasswordSchema } from "@/features/auth/schemas";

/**
 * Forms whose backend flows (email delivery, reset tokens, OTP) are not built yet.
 * They validate input, then say honestly that the step is unavailable — nothing
 * is sent and nothing is pretended.
 */
type Variant = "forgot-password" | "reset-password" | "verify-otp";

const schemas = {
  "forgot-password": emailOnlySchema,
  "reset-password": resetPasswordSchema,
  "verify-otp": otpSchema,
};

const unavailableMessage: Record<Variant, string> = {
  "forgot-password":
    "Password reset emails aren't available yet while email delivery is being set up. Contact the Kivanta team to regain access.",
  "reset-password": "Reset links aren't issued yet, so this form can't be completed.",
  "verify-otp": "Codes aren't sent yet while SMS delivery is being set up.",
};

const fields: Record<
  Variant,
  { name: string; label: string; type: string; autoComplete: string }[]
> = {
  "forgot-password": [{ name: "email", label: "Email", type: "email", autoComplete: "email" }],
  "reset-password": [
    { name: "password", label: "New password", type: "password", autoComplete: "new-password" },
    {
      name: "confirm_password",
      label: "Confirm new password",
      type: "password",
      autoComplete: "new-password",
    },
  ],
  "verify-otp": [
    { name: "code", label: "Verification code", type: "text", autoComplete: "one-time-code" },
  ],
};

const submitLabel: Record<Variant, string> = {
  "forgot-password": "Send reset link",
  "reset-password": "Set new password",
  "verify-otp": "Verify",
};

export function PendingAuthForm({ variant }: { variant: Variant }) {
  const [submitted, setSubmitted] = useState(false);
  const resolver = zodResolver(
    schemas[variant] as z.ZodType<Record<string, string>, Record<string, string>>,
  ) as unknown as Resolver<Record<string, string>>;
  const form = useForm<Record<string, string>>({ resolver });
  const { errors } = form.formState;
  const onSubmit = form.handleSubmit(() => setSubmitted(true));

  return (
    <form onSubmit={onSubmit} noValidate>
      <FieldGroup>
        {submitted ? (
          <Alert>
            <Info />
            <AlertTitle>Not available yet</AlertTitle>
            <AlertDescription>{unavailableMessage[variant]}</AlertDescription>
          </Alert>
        ) : null}
        {fields[variant].map((f) => (
          <Field key={f.name} data-invalid={!!errors[f.name] || undefined}>
            <FieldLabel htmlFor={f.name}>{f.label}</FieldLabel>
            <Input
              id={f.name}
              type={f.type}
              autoComplete={f.autoComplete}
              inputMode={variant === "verify-otp" ? "numeric" : undefined}
              maxLength={variant === "verify-otp" ? 6 : undefined}
              className={variant === "verify-otp" ? "font-mono" : undefined}
              aria-invalid={!!errors[f.name] || undefined}
              {...form.register(f.name)}
            />
            <FieldError errors={[errors[f.name] as { message?: string } | undefined]} />
          </Field>
        ))}
        <Button type="submit" size="lg" className="w-full">
          {submitLabel[variant]}
        </Button>
      </FieldGroup>
    </form>
  );
}
