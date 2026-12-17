"use client";

import { ApiRequestError } from "@kivanta/api-client";
import { CircleCheck, MailCheck } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { postJson } from "@/lib/http";

/**
 * Email verification. With a token, the person confirms with a click rather than
 * on page load: email security scanners open links automatically and would
 * otherwise use up the one-time token.
 */
export function VerifyEmailPanel({
  token,
  signedIn,
  email,
  verified,
}: {
  token: string | null;
  signedIn: boolean;
  email?: string;
  verified: boolean;
}) {
  const router = useRouter();
  const [state, setState] = useState<
    "idle" | "confirming" | "confirmed" | "invalid" | "sending" | "sent"
  >(verified ? "confirmed" : "idle");
  const [error, setError] = useState<string | null>(null);

  const confirm = async () => {
    setState("confirming");
    try {
      await postJson("/api/auth/email-verification/confirm", { token });
      setState("confirmed");
      router.refresh();
    } catch (err) {
      if (err instanceof ApiRequestError && err.status === 409) setState("invalid");
      else {
        setState("idle");
        setError(
          err instanceof Error ? err.message : "Your email couldn't be confirmed. Try again.",
        );
      }
    }
  };

  const resend = async () => {
    setState("sending");
    setError(null);
    try {
      await postJson("/api/auth/email-verification/request", {});
      setState("sent");
    } catch (err) {
      setState(token ? "invalid" : "idle");
      setError(
        err instanceof ApiRequestError && err.status === 429
          ? "Too many requests. Wait a minute and try again."
          : "The email couldn't be sent. Try again.",
      );
    }
  };

  if (state === "confirmed") {
    return (
      <Alert>
        <CircleCheck className="text-success" />
        <AlertTitle>Your email is confirmed</AlertTitle>
      </Alert>
    );
  }

  const resendButton = signedIn ? (
    <Button variant="outline" size="lg" onClick={resend} disabled={state === "sending"}>
      {state === "sending" ? <Spinner data-icon="inline-start" /> : null}
      Send a new link
    </Button>
  ) : null;

  return (
    <div className="grid gap-4">
      {error ? (
        <Alert variant="destructive">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ) : null}
      {state === "sent" ? (
        <Alert>
          <MailCheck />
          <AlertTitle>Check your email</AlertTitle>
          <AlertDescription>
            We&apos;ve sent a new link{email ? ` to ${email}` : ""}. It works for 24 hours.
          </AlertDescription>
        </Alert>
      ) : state === "invalid" ? (
        <Alert variant="destructive">
          <AlertTitle>This link is invalid or has expired</AlertTitle>
          <AlertDescription>
            {signedIn ? "Send yourself a new link." : "Sign in to send yourself a new link."}
          </AlertDescription>
        </Alert>
      ) : token ? (
        <Button size="lg" onClick={confirm} disabled={state === "confirming"}>
          {state === "confirming" ? <Spinner data-icon="inline-start" /> : null}
          Confirm my email
        </Button>
      ) : (
        <Alert>
          <MailCheck />
          <AlertTitle>Check your email</AlertTitle>
          <AlertDescription>
            {email
              ? `We sent a confirmation link to ${email}. `
              : "We sent you a confirmation link. "}
            It works for 24 hours.
          </AlertDescription>
        </Alert>
      )}
      {state !== "sent" && (state === "invalid" || !token) ? resendButton : null}
    </div>
  );
}
