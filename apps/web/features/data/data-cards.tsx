"use client";

import { ApiRequestError, type DataExport, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Download } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { toast } from "sonner";

import { StatusText } from "@/components/kivanta/status-text";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { browserApi } from "@/lib/api/browser";
import { formatDate, formatDateTime } from "@/lib/format";

function sentence(message: string) {
  return message.charAt(0).toUpperCase() + message.slice(1) + (message.endsWith(".") ? "" : ".");
}

function fieldErrors(err: unknown): Record<string, string> {
  return err instanceof ApiRequestError
    ? Object.fromEntries(err.details.map((d) => [d.field, sentence(d.message)]))
    : {};
}

function size(bytes: number | null | undefined) {
  if (!bytes) return "";
  return bytes < 1024 * 1024
    ? `${Math.max(1, Math.round(bytes / 1024))} KB`
    : `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/**
 * Data exports: a ZIP of the person's own data, or (owners) the
 * organisation's. Built in the background; downloadable for 7 days.
 */
export function ExportsCard({ organizationId }: { organizationId?: string }) {
  const queryClient = useQueryClient();
  const key = ["exports", organizationId ?? "me"];
  const exports = useQuery({
    queryKey: key,
    queryFn: async () =>
      organizationId
        ? unwrap(
            await browserApi.GET("/v1/organizations/{organization_id}/exports", {
              params: { path: { organization_id: organizationId } },
            }),
          )
        : unwrap(await browserApi.GET("/v1/me/exports")),
    // Check back while one is being prepared.
    refetchInterval: (q) =>
      q.state.data?.some((e: DataExport) => e.status === "pending") ? 5000 : false,
  });
  const request = useMutation({
    mutationFn: async () =>
      organizationId
        ? unwrap(
            await browserApi.POST("/v1/organizations/{organization_id}/exports", {
              params: { path: { organization_id: organizationId } },
            }),
          )
        : unwrap(await browserApi.POST("/v1/me/exports")),
    onSuccess: () => {
      toast.success("Preparing your export. We'll email you when it's ready.");
      void queryClient.invalidateQueries({ queryKey: key });
    },
    onError: (err) =>
      toast.error(err instanceof Error ? err.message : "Couldn't start the export."),
  });
  const pending = exports.data?.some((e) => e.status === "pending") ?? false;
  const href = (id: string) =>
    organizationId
      ? `/api/proxy/v1/organizations/${organizationId}/exports/${id}/download`
      : `/api/proxy/v1/me/exports/${id}/download`;

  return (
    <Card>
      <CardHeader>
        <CardTitle>{organizationId ? "Export organisation data" : "Export your data"}</CardTitle>
        <CardDescription>
          {organizationId
            ? "A ZIP of payments, refunds, payouts and invoices (CSV), plus members, projects and the audit log. Payer numbers are masked."
            : "A ZIP of your profile, the organisations you belong to, your sign-ins and what you've done in Kivanta."}{" "}
          We email you when it&apos;s ready; you can download it for 7 days.
        </CardDescription>
        <CardAction>
          <Button
            variant="outline"
            disabled={pending || request.isPending}
            onClick={() => request.mutate()}
          >
            {request.isPending ? <Spinner data-icon="inline-start" /> : null}
            {pending ? "Preparing…" : "Request export"}
          </Button>
        </CardAction>
      </CardHeader>
      {exports.isPending ? (
        <CardContent>
          <Skeleton className="h-10" />
        </CardContent>
      ) : exports.data && exports.data.length > 0 ? (
        <CardContent>
          <ul className="grid divide-y divide-border text-ui">
            {exports.data.map((e) => (
              <li key={e.id} className="flex flex-wrap items-center gap-x-4 gap-y-1 py-3">
                <span className="min-w-0 flex-1">
                  Requested {formatDateTime(e.created_at)}
                  {e.status === "ready" && e.expires_at ? (
                    <span className="block text-muted-foreground">
                      {size(e.size_bytes)} · until {formatDate(e.expires_at)}
                    </span>
                  ) : null}
                </span>
                {e.status === "ready" ? (
                  <Button
                    variant="outline"
                    size="sm"
                    render={<a href={href(e.id)} download />}
                    nativeButton={false}
                  >
                    <Download data-icon="inline-start" /> Download
                  </Button>
                ) : e.status === "pending" ? (
                  <StatusText tone="off">Preparing</StatusText>
                ) : e.status === "failed" ? (
                  <StatusText tone="blocked">Failed, request again</StatusText>
                ) : (
                  <StatusText tone="off">Deleted</StatusText>
                )}
              </li>
            ))}
          </ul>
        </CardContent>
      ) : null}
    </Card>
  );
}

function DangerCard({
  title,
  description,
  action,
  children,
}: {
  title: string;
  description: React.ReactNode;
  action: React.ReactNode;
  children?: React.ReactNode;
}) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>{title}</CardTitle>
        <CardDescription>{description}</CardDescription>
        <CardAction>{action}</CardAction>
      </CardHeader>
      {children ? <CardContent>{children}</CardContent> : null}
    </Card>
  );
}

/** Close your own account (password, and a code when two-factor is on). */
export function CloseAccountCard({ mfaEnabled }: { mfaEnabled: boolean }) {
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const close = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/me/close", {
          body: { password, code: mfaEnabled ? code.trim() : null },
        }),
      ),
    onSuccess: async () => {
      await fetch("/api/auth/logout", { method: "POST" });
      router.replace("/auth/login?closed=1");
      router.refresh();
    },
  });
  const errors = fieldErrors(close.error);
  const general =
    close.error && !Object.keys(errors).length
      ? close.error instanceof Error
        ? sentence(close.error.message)
        : "Couldn't close your account."
      : null;

  return (
    <DangerCard
      title="Close your account"
      description="You'll be signed out everywhere and your name, email and phone are removed. Payment records you took part in are kept without your details. If you're the only owner of an organisation, close it or add another owner first."
      action={
        <Button variant="destructive" onClick={() => setOpen(true)}>
          Close account
        </Button>
      }
    >
      <Dialog
        open={open}
        onOpenChange={(o) => {
          setOpen(o);
          if (!o) close.reset();
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Close your account?</DialogTitle>
            <DialogDescription>
              This can&apos;t be undone. Download your data first if you want a copy.
            </DialogDescription>
          </DialogHeader>
          <form
            noValidate
            onSubmit={(ev) => {
              ev.preventDefault();
              close.mutate();
            }}
          >
            <FieldGroup>
              {general ? (
                <Alert variant="destructive">
                  <AlertTitle>Your account is still open</AlertTitle>
                  <AlertDescription>{general}</AlertDescription>
                </Alert>
              ) : null}
              <Field data-invalid={!!errors.password}>
                <FieldLabel htmlFor="close-password">Password</FieldLabel>
                <Input
                  id="close-password"
                  type="password"
                  autoComplete="current-password"
                  value={password}
                  aria-invalid={!!errors.password}
                  onChange={(ev) => setPassword(ev.target.value)}
                />
                <FieldError>{errors.password}</FieldError>
              </Field>
              {mfaEnabled ? (
                <Field data-invalid={!!errors.code}>
                  <FieldLabel htmlFor="close-code">Two-factor code</FieldLabel>
                  <Input
                    id="close-code"
                    inputMode="numeric"
                    autoComplete="one-time-code"
                    value={code}
                    aria-invalid={!!errors.code}
                    onChange={(ev) => setCode(ev.target.value)}
                  />
                  <FieldDescription>
                    From your authenticator app, or a recovery code.
                  </FieldDescription>
                  <FieldError>{errors.code}</FieldError>
                </Field>
              ) : null}
              <DialogFooter>
                <Button type="button" variant="outline" onClick={() => setOpen(false)}>
                  Keep my account
                </Button>
                <Button type="submit" variant="destructive" disabled={close.isPending || !password}>
                  {close.isPending ? <Spinner data-icon="inline-start" /> : null}
                  Close my account
                </Button>
              </DialogFooter>
            </FieldGroup>
          </form>
        </DialogContent>
      </Dialog>
    </DangerCard>
  );
}

/**
 * Close the organisation (owners). The API lists what still blocks it and
 * refuses the close until those are cleared.
 */
export function CloseOrganizationCard({
  organizationId,
  name,
}: {
  organizationId: string;
  name: string;
}) {
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const [confirmName, setConfirmName] = useState("");
  const [password, setPassword] = useState("");
  const check = useQuery({
    queryKey: ["closure", organizationId],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/close", {
          params: { path: { organization_id: organizationId } },
        }),
      ),
  });
  const close = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/organizations/{organization_id}/close", {
          params: { path: { organization_id: organizationId } },
          body: { password, confirm_name: confirmName },
        }),
      ),
    onSuccess: () => {
      toast.success(`${name} is closed`);
      router.replace("/dashboard");
      router.refresh();
    },
  });
  const blockers = check.data?.blockers ?? [];
  const errors = fieldErrors(close.error);
  const general =
    close.error && !Object.keys(errors).length
      ? close.error instanceof Error
        ? sentence(close.error.message)
        : "Couldn't close the organisation."
      : null;

  return (
    <DangerCard
      title={`Close ${name}`}
      description="Payment links, the dashboard and API keys stop working for everyone. Payment, payout and invoice records are kept for the period the law requires. Export your data first; you won't be able to afterwards."
      action={
        <Button
          variant="destructive"
          disabled={check.isPending || blockers.length > 0}
          onClick={() => setOpen(true)}
        >
          Close organisation
        </Button>
      }
    >
      {blockers.length > 0 ? (
        <Alert>
          <AlertTitle>Before you can close {name}</AlertTitle>
          <AlertDescription>
            <ul className="list-disc pl-4">
              {blockers.map((b) => (
                <li key={b}>{b}</li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      ) : null}
      <Dialog
        open={open}
        onOpenChange={(o) => {
          setOpen(o);
          if (!o) close.reset();
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Close {name}?</DialogTitle>
            <DialogDescription>
              This can&apos;t be undone. Everyone loses access, and customers can&apos;t pay through
              its links any more.
            </DialogDescription>
          </DialogHeader>
          <form
            noValidate
            onSubmit={(ev) => {
              ev.preventDefault();
              close.mutate();
            }}
          >
            <FieldGroup>
              {general ? (
                <Alert variant="destructive">
                  <AlertTitle>{name} is still open</AlertTitle>
                  <AlertDescription>{general}</AlertDescription>
                </Alert>
              ) : null}
              <Field data-invalid={!!errors.confirm_name}>
                <FieldLabel htmlFor="close-org-name">Type {name} to confirm</FieldLabel>
                <Input
                  id="close-org-name"
                  autoComplete="off"
                  value={confirmName}
                  aria-invalid={!!errors.confirm_name}
                  onChange={(ev) => setConfirmName(ev.target.value)}
                />
                <FieldError>{errors.confirm_name}</FieldError>
              </Field>
              <Field data-invalid={!!errors.password}>
                <FieldLabel htmlFor="close-org-password">Your password</FieldLabel>
                <Input
                  id="close-org-password"
                  type="password"
                  autoComplete="current-password"
                  value={password}
                  aria-invalid={!!errors.password}
                  onChange={(ev) => setPassword(ev.target.value)}
                />
                <FieldError>{errors.password}</FieldError>
              </Field>
              <DialogFooter>
                <Button type="button" variant="outline" onClick={() => setOpen(false)}>
                  Keep it open
                </Button>
                <Button
                  type="submit"
                  variant="destructive"
                  disabled={close.isPending || !password || !confirmName}
                >
                  {close.isPending ? <Spinner data-icon="inline-start" /> : null}
                  Close {name}
                </Button>
              </DialogFooter>
            </FieldGroup>
          </form>
        </DialogContent>
      </Dialog>
    </DangerCard>
  );
}
