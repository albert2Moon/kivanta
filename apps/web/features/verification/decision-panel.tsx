"use client";

import { unwrap } from "@kivanta/api-client";
import { useMutation } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { Alert, AlertDescription } from "@/components/ui/alert";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Spinner } from "@/components/ui/spinner";
import { Textarea } from "@/components/ui/textarea";
import { browserApi } from "@/lib/api/browser";

/** Approve (with confirmation) or reject (with a reason the organisation sees). */
export function DecisionPanel({
  verificationId,
  organizationName,
}: {
  verificationId: string;
  organizationName: string;
}) {
  const router = useRouter();
  const [mode, setMode] = useState<"idle" | "approve" | "reject">("idle");
  const [reason, setReason] = useState("");
  const decide = useMutation({
    mutationFn: async (input: { decision: "approve" | "reject"; reason?: string }) =>
      unwrap(
        await browserApi.POST("/v1/admin/verifications/{verification_id}/decision", {
          params: { path: { verification_id: verificationId } },
          body: input,
        }),
      ),
    onSuccess: (_, input) => {
      toast.success(
        input.decision === "approve"
          ? `${organizationName} is verified`
          : `${organizationName} was asked to update their documents`,
      );
      setMode("idle");
      router.refresh();
    },
  });

  return (
    <div className="grid gap-4">
      {decide.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{decide.error.message}</AlertDescription>
        </Alert>
      ) : null}
      {mode === "reject" ? (
        <form
          className="grid gap-3"
          onSubmit={(e) => {
            e.preventDefault();
            decide.mutate({ decision: "reject", reason: reason.trim() });
          }}
        >
          <Field>
            <FieldLabel htmlFor="reason">What needs fixing?</FieldLabel>
            <Textarea
              id="reason"
              rows={4}
              maxLength={1000}
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              autoFocus
            />
            <FieldDescription>
              The organisation sees this message and gets it by email.
            </FieldDescription>
          </Field>
          <div className="flex justify-end gap-2">
            <Button variant="outline" type="button" onClick={() => setMode("idle")}>
              Cancel
            </Button>
            <Button
              variant="destructive"
              type="submit"
              disabled={!reason.trim() || decide.isPending}
            >
              {decide.isPending ? <Spinner data-icon="inline-start" /> : null}
              Reject verification
            </Button>
          </div>
        </form>
      ) : (
        <div className="flex flex-wrap gap-2">
          <Button onClick={() => setMode("approve")}>Approve</Button>
          <Button variant="outline" onClick={() => setMode("reject")}>
            Reject
          </Button>
        </div>
      )}
      <AlertDialog open={mode === "approve"} onOpenChange={(o) => !o && setMode("idle")}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Approve {organizationName}?</AlertDialogTitle>
            <AlertDialogDescription>
              Confirm you&apos;ve checked every required document. The organisation is marked
              verified and its owners are emailed.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              disabled={decide.isPending}
              onClick={() => decide.mutate({ decision: "approve" })}
            >
              Approve
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
