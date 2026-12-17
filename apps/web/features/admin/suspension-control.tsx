"use client";

import { ApiRequestError } from "@kivanta/api-client";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Spinner } from "@/components/ui/spinner";
import { Textarea } from "@/components/ui/textarea";

/**
 * Suspend (with a required reason) or restore an organisation or user.
 * `endpoint` is the API suspension path below /api/proxy.
 */
export function SuspensionControl({
  endpoint,
  suspended,
  name,
  consequence,
}: {
  endpoint: string;
  suspended: boolean;
  name: string;
  /** What suspending does, shown in the dialog. */
  consequence: string;
}) {
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const send = async (body: { suspended: boolean; reason?: string }) => {
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/proxy${endpoint}`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(body),
      });
      if (!res.ok) throw ApiRequestError.from(res.status, await res.json().catch(() => null));
      toast.success(body.suspended ? `${name} is suspended` : `${name} is active again`);
      setOpen(false);
      setReason("");
      router.refresh();
    } catch (err) {
      setError(err instanceof Error ? err.message : "That didn't work. Try again.");
    } finally {
      setBusy(false);
    }
  };

  if (suspended) {
    return (
      <Button variant="outline" disabled={busy} onClick={() => send({ suspended: false })}>
        {busy ? <Spinner data-icon="inline-start" /> : null}
        Restore access
      </Button>
    );
  }
  return (
    <>
      <Button variant="destructive" onClick={() => setOpen(true)}>
        Suspend
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Suspend {name}?</DialogTitle>
            <DialogDescription>{consequence}</DialogDescription>
          </DialogHeader>
          <form
            className="grid gap-4"
            onSubmit={(e) => {
              e.preventDefault();
              send({ suspended: true, reason: reason.trim() });
            }}
          >
            {error ? (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <Field>
              <FieldLabel htmlFor="suspension-reason">Reason</FieldLabel>
              <Textarea
                id="suspension-reason"
                rows={3}
                maxLength={1000}
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                autoFocus
              />
              <FieldDescription>Kept on record and in the audit log.</FieldDescription>
            </Field>
            <DialogFooter>
              <Button variant="outline" type="button" onClick={() => setOpen(false)}>
                Cancel
              </Button>
              <Button variant="destructive" type="submit" disabled={!reason.trim() || busy}>
                {busy ? <Spinner data-icon="inline-start" /> : null}
                Suspend
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </>
  );
}

/** Ends every session of a user. */
export function SignOutEverywhere({
  userId,
  name,
  sessions,
}: {
  userId: string;
  name: string;
  sessions: number;
}) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setBusy(true);
    try {
      const res = await fetch(`/api/proxy/v1/admin/users/${userId}/sessions/revoke`, {
        method: "POST",
      });
      const body = await res.json().catch(() => null);
      if (!res.ok) throw ApiRequestError.from(res.status, body);
      toast.success(
        `${name} was signed out of ${body.data.ended} session${body.data.ended === 1 ? "" : "s"}`,
      );
      router.refresh();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "That didn't work.");
    } finally {
      setBusy(false);
    }
  };
  return (
    <Button variant="outline" disabled={busy || sessions === 0} onClick={run}>
      {busy ? <Spinner data-icon="inline-start" /> : null}
      Sign out everywhere
    </Button>
  );
}
