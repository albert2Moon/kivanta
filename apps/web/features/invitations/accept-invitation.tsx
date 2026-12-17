"use client";

import { ApiRequestError, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Users } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { browserApi } from "@/lib/api/browser";
import { formatDate, roleLabel } from "@/lib/format";

export function AcceptInvitation({
  token,
  signedInEmail,
}: {
  token: string | null;
  signedInEmail: string | null;
}) {
  const router = useRouter();
  const preview = useQuery({
    queryKey: ["invitation-preview", token],
    enabled: Boolean(token),
    retry: false,
    queryFn: async () =>
      unwrap(await browserApi.POST("/v1/invitations/preview", { body: { token: token ?? "" } })),
  });
  const accept = useMutation({
    mutationFn: async () =>
      unwrap(await browserApi.POST("/v1/invitations/accept", { body: { token: token ?? "" } })),
    onSuccess: async (result) => {
      // Show the organisation they just joined.
      await fetch("/api/active-organization", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ organization_id: result.organization_id }),
      });
      router.replace(
        result.organization_kind === "business" ? "/dashboard/business" : "/dashboard/developer",
      );
      router.refresh();
    },
  });

  if (
    !token ||
    (preview.isError && preview.error instanceof ApiRequestError && preview.error.status === 404)
  ) {
    return (
      <Alert variant="destructive">
        <AlertTitle>This invitation link isn&apos;t valid</AlertTitle>
        <AlertDescription>
          It may have been replaced by a newer invitation. Ask the person who invited you to send it
          again.
        </AlertDescription>
      </Alert>
    );
  }
  if (preview.isError) {
    return (
      <Alert variant="destructive">
        <AlertDescription>{preview.error.message}</AlertDescription>
      </Alert>
    );
  }
  if (!preview.data) return <Skeleton className="h-48" />;

  const inv = preview.data;
  const here = `/invitations/accept?token=${encodeURIComponent(token)}`;
  const emailMatches = signedInEmail === inv.email;

  const details = (
    <Card>
      <CardHeader>
        <Users className="mb-1 size-5 text-muted-foreground" aria-hidden />
        <CardTitle>{inv.organization_name}</CardTitle>
      </CardHeader>
      <CardContent>
        <dl className="grid gap-2 text-ui">
          <Row label="Invited by" value={inv.invited_by_name} />
          <Row label="Your role" value={roleLabel(inv.role)} />
          <Row label="Sent to" value={inv.email} />
          {inv.state === "pending" ? (
            <Row label="Valid until" value={formatDate(inv.expires_at)} />
          ) : null}
        </dl>
      </CardContent>
    </Card>
  );

  if (inv.state !== "pending") {
    const message = {
      accepted: "This invitation has already been accepted.",
      revoked: "This invitation was cancelled.",
      expired: "This invitation has expired.",
    }[inv.state];
    return (
      <div className="grid gap-4">
        {details}
        <Alert>
          <AlertTitle>{message}</AlertTitle>
          <AlertDescription>
            {inv.state === "accepted"
              ? "Sign in to open your dashboard."
              : `Ask ${inv.invited_by_name} to send you a new invitation.`}
          </AlertDescription>
        </Alert>
        {inv.state === "accepted" ? (
          <Button size="lg" render={<Link href="/onboarding" />} nativeButton={false}>
            Go to my dashboard
          </Button>
        ) : null}
      </div>
    );
  }

  if (!signedInEmail) {
    const register =
      `/auth/register?email=${encodeURIComponent(inv.email)}&next=${encodeURIComponent(here)}` as Route;
    const login = `/auth/login?next=${encodeURIComponent(here)}` as Route;
    return (
      <div className="grid gap-4">
        {details}
        <p className="text-ui text-muted-foreground">
          Create an account with {inv.email}, or sign in if you already have one.
        </p>
        <Button size="lg" render={<Link href={register} />} nativeButton={false}>
          Create account and join
        </Button>
        <Button variant="outline" size="lg" render={<Link href={login} />} nativeButton={false}>
          Sign in
        </Button>
      </div>
    );
  }

  if (!emailMatches) {
    const signOut = async () => {
      await fetch("/api/auth/logout", { method: "POST" });
      router.replace(`/auth/login?next=${encodeURIComponent(here)}` as Route);
      router.refresh();
    };
    return (
      <div className="grid gap-4">
        {details}
        <Alert variant="destructive">
          <AlertTitle>This invitation was sent to {inv.email}</AlertTitle>
          <AlertDescription>
            You&apos;re signed in as {signedInEmail}. Sign in with {inv.email} to accept it.
          </AlertDescription>
        </Alert>
        <Button variant="outline" size="lg" onClick={signOut}>
          Sign out and switch account
        </Button>
      </div>
    );
  }

  return (
    <div className="grid gap-4">
      {details}
      {accept.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{accept.error.message}</AlertDescription>
        </Alert>
      ) : null}
      <Button size="lg" onClick={() => accept.mutate()} disabled={accept.isPending}>
        {accept.isPending ? <Spinner data-icon="inline-start" /> : null}
        Join {inv.organization_name}
      </Button>
    </div>
  );
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between gap-4">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="text-right font-medium break-all">{value}</dd>
    </div>
  );
}
