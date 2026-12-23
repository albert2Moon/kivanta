"use client";

import { unwrap } from "@kivanta/api-client";
import { useMutation } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Spinner } from "@/components/ui/spinner";
import { QrCode } from "@/features/business-payments/qr-code";
import { browserApi } from "@/lib/api/browser";

/**
 * Turns on two-factor sign-in with an authenticator app. Kivanta Control
 * requires it (the API refuses every Control request until it is on); for
 * business and developer accounts it is recommended, unless an owner requires
 * it for their organisation (`description` then says who).
 */
export function MfaSetup({
  required = true,
  description,
}: {
  required?: boolean;
  description?: string;
}) {
  const router = useRouter();
  const [code, setCode] = useState("");
  const [recovery, setRecovery] = useState<string[] | null>(null);
  const setup = useMutation({
    mutationFn: async () => unwrap(await browserApi.POST("/v1/me/mfa/setup")),
    onError: (e) => toast.error(e.message),
  });
  const enable = useMutation({
    mutationFn: async () =>
      unwrap(await browserApi.POST("/v1/me/mfa/enable", { body: { code: code.trim() } })),
    onSuccess: (data) => setRecovery(data.recovery_codes),
  });

  if (recovery)
    return (
      <Card className="max-w-xl">
        <CardHeader>
          <CardTitle>Save your recovery codes</CardTitle>
          <CardDescription>
            Two-factor sign-in is on. If you lose your phone, each of these codes signs you in once.
            Keep them somewhere safe, away from this computer. They are shown only now.
          </CardDescription>
        </CardHeader>
        <CardContent className="grid gap-4">
          <ul className="grid grid-cols-2 gap-2 font-mono text-code">
            {recovery.map((c) => (
              <li key={c}>{c}</li>
            ))}
          </ul>
          <div className="flex flex-wrap gap-2">
            <Button
              variant="outline"
              onClick={() => {
                void navigator.clipboard.writeText(recovery.join("\n"));
                toast.success("Recovery codes copied");
              }}
            >
              Copy codes
            </Button>
            <Button onClick={() => router.refresh()}>I&apos;ve saved them, continue</Button>
          </div>
        </CardContent>
      </Card>
    );

  return (
    <Card className="max-w-xl">
      <CardHeader>
        <CardTitle>Turn on two-factor sign-in</CardTitle>
        <CardDescription>
          {description ??
            (required
              ? "Kivanta Control can move money for every business, so staff sign in with a password and a code from an authenticator app (Google Authenticator, Microsoft Authenticator, 1Password or similar)."
              : "Recommended. Someone who learns your password still can't sign in without a code from your phone. Use any authenticator app (Google Authenticator, Microsoft Authenticator, 1Password or similar).")}
        </CardDescription>
      </CardHeader>
      <CardContent>
        {!setup.data ? (
          <Button disabled={setup.isPending} onClick={() => setup.mutate()}>
            {setup.isPending ? <Spinner data-icon="inline-start" /> : null}
            Set up authenticator app
          </Button>
        ) : (
          <form
            noValidate
            onSubmit={(e) => {
              e.preventDefault();
              enable.mutate();
            }}
          >
            <FieldGroup>
              <div className="grid gap-3">
                <p className="text-ui">1. Scan this code with your authenticator app.</p>
                <QrCode value={setup.data.otpauth_uri} label="QR code for your authenticator app" />
                <p className="text-caption text-muted-foreground">
                  Can&apos;t scan? Enter this key by hand:{" "}
                  <span className="font-mono text-code break-all">{setup.data.secret}</span>
                </p>
              </div>
              {enable.isError ? (
                <Alert variant="destructive">
                  <AlertTitle>That code didn&apos;t work</AlertTitle>
                  <AlertDescription>{enable.error.message}</AlertDescription>
                </Alert>
              ) : null}
              <Field>
                <FieldLabel htmlFor="mfa-enable-code">
                  2. Enter the 6-digit code it shows
                </FieldLabel>
                <Input
                  id="mfa-enable-code"
                  inputMode="numeric"
                  autoComplete="one-time-code"
                  maxLength={6}
                  value={code}
                  onChange={(e) => setCode(e.target.value)}
                  placeholder="123456"
                />
                <FieldDescription>
                  Turning this on signs you out on your other devices.
                </FieldDescription>
              </Field>
              <div>
                <Button type="submit" disabled={enable.isPending || code.trim().length !== 6}>
                  {enable.isPending ? <Spinner data-icon="inline-start" /> : null}
                  Turn on
                </Button>
              </div>
            </FieldGroup>
          </form>
        )}
      </CardContent>
    </Card>
  );
}
