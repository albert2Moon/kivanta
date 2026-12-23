"use client";

import { unwrap } from "@kivanta/api-client";
import { useMutation } from "@tanstack/react-query";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { browserApi } from "@/lib/api/browser";

/**
 * Uses an email-change link. Nothing happens until the button is pressed, so
 * mail scanners that open links can't confirm or cancel a change.
 */
export function EmailChangePanel({ token, cancel }: { token: string | null; cancel: boolean }) {
  const confirm = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/auth/email-change/confirm", { body: { token: token ?? "" } }),
      ),
  });
  const stop = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/auth/email-change/cancel", { body: { token: token ?? "" } }),
      ),
  });

  if (!token)
    return (
      <Alert variant="destructive">
        <AlertTitle>This link is incomplete</AlertTitle>
        <AlertDescription>Open the link from the email again, or copy all of it.</AlertDescription>
      </Alert>
    );

  if (confirm.isSuccess)
    return (
      <Alert>
        <AlertTitle>
          {confirm.data.completed ? "Your sign-in email has changed" : "Address confirmed"}
        </AlertTitle>
        <AlertDescription>
          {confirm.data.completed
            ? `Sign in with ${confirm.data.new_email} from now on.`
            : confirm.data.address === "new"
              ? "Now confirm with the link we sent to your current address."
              : `Now confirm with the link we sent to ${confirm.data.new_email}.`}
        </AlertDescription>
      </Alert>
    );

  if (stop.isSuccess)
    return (
      <Alert>
        <AlertTitle>The email change is cancelled</AlertTitle>
        <AlertDescription>
          Your sign-in email stays the same. If you didn&apos;t ask for the change, sign in and
          change your password now.
        </AlertDescription>
      </Alert>
    );

  const failed = confirm.error ?? stop.error;
  const busy = confirm.isPending || stop.isPending;
  return (
    <div className="grid gap-4">
      {failed ? (
        <Alert variant="destructive">
          <AlertTitle>That didn&apos;t work</AlertTitle>
          <AlertDescription>{failed.message}</AlertDescription>
        </Alert>
      ) : null}
      {cancel ? (
        <Button variant="destructive" disabled={busy} onClick={() => stop.mutate()}>
          {stop.isPending ? <Spinner data-icon="inline-start" /> : null}
          Cancel the email change
        </Button>
      ) : (
        <Button disabled={busy} onClick={() => confirm.mutate()}>
          {confirm.isPending ? <Spinner data-icon="inline-start" /> : null}
          Confirm the email change
        </Button>
      )}
    </div>
  );
}
