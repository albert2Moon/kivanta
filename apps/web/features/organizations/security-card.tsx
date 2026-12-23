"use client";

import { ApiRequestError, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { Route } from "next";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { StatusText } from "@/components/kivanta/status-text";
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
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, FieldLabel } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { browserApi } from "@/lib/api/browser";
import { formatDate } from "@/lib/format";

/**
 * Two-factor requirement for the organisation. Owners turn it on or off; the
 * API refuses everyone else and decides who is let in.
 */
export function SecurityCard({
  organizationId,
  isOwner,
  ownMfaEnabled,
  accountHref,
  teamHref,
}: {
  organizationId: string;
  isOwner: boolean;
  ownMfaEnabled: boolean;
  accountHref: string;
  teamHref: string;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const [confirming, setConfirming] = useState<boolean | null>(null);
  const key = ["organization", organizationId, "security"];
  const settings = useQuery({
    queryKey: key,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/security", {
          params: { path: { organization_id: organizationId } },
        }),
      ),
  });
  const save = useMutation({
    mutationFn: async (required: boolean) => {
      const result = await browserApi.PUT("/v1/organizations/{organization_id}/security", {
        params: { path: { organization_id: organizationId } },
        body: { mfa_required: required },
      });
      if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
    },
    onSuccess: async (_, required) => {
      toast.success(required ? "Two-factor is now required" : "Two-factor is no longer required");
      setConfirming(null);
      await queryClient.invalidateQueries({ queryKey: key });
      router.refresh();
    },
    onError: (e) => {
      setConfirming(null);
      toast.error(e.message);
    },
  });

  if (settings.isPending) return <Skeleton className="h-40" />;
  if (settings.isError)
    return (
      <Alert variant="destructive">
        <AlertDescription>{settings.error.message}</AlertDescription>
      </Alert>
    );
  const s = settings.data;
  const missing = s.members_without_mfa;
  return (
    <Card>
      <CardHeader>
        <CardTitle>Security</CardTitle>
        <CardAction>
          <StatusText tone={s.mfa_required ? "on" : "off"}>
            {s.mfa_required ? "Two-factor required" : "Two-factor optional"}
          </StatusText>
        </CardAction>
      </CardHeader>
      <CardContent className="grid gap-4">
        <p className="text-ui text-muted-foreground">
          {s.mfa_required
            ? `Everyone signs in with a password and a code from an authenticator app. Required since ${formatDate(s.mfa_required_at)}${s.mfa_required_by_name ? ` by ${s.mfa_required_by_name}` : ""}.`
            : "When required, every member signs in with a password and a code from an authenticator app. Members without it are emailed and can't use this account until they set it up. API keys keep working."}
        </p>
        <p className="text-ui">
          {missing === 0 ? (
            `All ${s.active_members} active ${s.active_members === 1 ? "member has" : "members have"} two-factor on.`
          ) : (
            <>
              {missing} of {s.active_members} active members {missing === 1 ? "hasn't" : "haven't"}{" "}
              turned on two-factor yet.{" "}
              <Link
                href={teamHref as Route}
                className="font-medium text-primary underline-offset-4 hover:underline"
              >
                See who
              </Link>
            </>
          )}
        </p>
        <Field orientation="horizontal">
          <Switch
            id="require-mfa"
            checked={s.mfa_required}
            // Owners only; turning it on also needs the owner's own two-factor.
            disabled={!isOwner || save.isPending || (!s.mfa_required && !ownMfaEnabled)}
            onCheckedChange={(checked) => setConfirming(checked)}
          />
          <FieldLabel htmlFor="require-mfa">Require two-factor for every member</FieldLabel>
        </Field>
        {isOwner ? (
          s.mfa_required || ownMfaEnabled ? null : (
            <p className="text-ui text-muted-foreground">
              Turn on two-factor for your own account first, on your{" "}
              <Link
                href={accountHref as Route}
                className="font-medium text-primary underline-offset-4 hover:underline"
              >
                Account page
              </Link>
              .
            </p>
          )
        ) : (
          <p className="text-caption text-muted-foreground">Only owners can change this.</p>
        )}
      </CardContent>
      <AlertDialog open={confirming !== null} onOpenChange={(o) => !o && setConfirming(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              {confirming ? "Require two-factor for everyone?" : "Stop requiring two-factor?"}
            </AlertDialogTitle>
            <AlertDialogDescription>
              {confirming
                ? missing > 0
                  ? `${missing} ${missing === 1 ? "member" : "members"} without two-factor will be emailed and can't use this account until they set it up. Members can't turn two-factor off while it is required.`
                  : "Every member already has two-factor on. From now on nobody can turn it off, and new members set it up before they start."
                : "Members will be able to turn two-factor off again. Those who have it keep it."}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              disabled={save.isPending}
              onClick={(e) => {
                e.preventDefault();
                if (confirming !== null) save.mutate(confirming);
              }}
            >
              {confirming ? "Require two-factor" : "Stop requiring"}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </Card>
  );
}
