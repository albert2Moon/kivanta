"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Field, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { otpSchema } from "@/features/auth/schemas";

/**
 * The SMS one-time-code form. SMS delivery is not built yet, so the form validates
 * input and then says honestly that codes aren't sent — nothing is pretended.
 */
export function OtpForm() {
  const [submitted, setSubmitted] = useState(false);
  const form = useForm<{ code: string }>({
    resolver: zodResolver(otpSchema),
    defaultValues: { code: "" },
  });
  const { errors } = form.formState;
  const onSubmit = form.handleSubmit(() => setSubmitted(true));

  return (
    <form onSubmit={onSubmit} noValidate>
      <FieldGroup>
        {submitted ? (
          <Alert>
            <Info />
            <AlertTitle>Not available yet</AlertTitle>
            <AlertDescription>
              Codes aren&apos;t sent yet while SMS delivery is being set up.
            </AlertDescription>
          </Alert>
        ) : null}
        <Field data-invalid={!!errors.code || undefined}>
          <FieldLabel htmlFor="code">Verification code</FieldLabel>
          <Input
            id="code"
            inputMode="numeric"
            autoComplete="one-time-code"
            maxLength={6}
            className="font-mono"
            aria-invalid={!!errors.code || undefined}
            {...form.register("code")}
          />
          <FieldError errors={[errors.code]} />
        </Field>
        <Button type="submit" size="lg" className="w-full">
          Verify
        </Button>
      </FieldGroup>
    </form>
  );
}
