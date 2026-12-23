"use client";

import {
  type NotificationCategory,
  type NotificationPreference,
  unwrap,
} from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { browserApi } from "@/lib/api/browser";

const key = ["me", "notifications"];

const copy: Record<NotificationCategory, { title: string; description: string }> = {
  payout_results: {
    title: "Payout results",
    description:
      "When a payout to your organisation's payout number is paid or doesn't go through.",
  },
  refund_approvals: {
    title: "Refunds waiting for approval",
    description: "When a teammate asks for a refund above your approval threshold.",
  },
  work_assignments: {
    title: "Work assigned to you",
    description: "When another staff member assigns you a case or review in Control.",
  },
};

/**
 * Which routine emails this person gets. The API lists only the kinds that
 * apply to them; security and account emails are always sent.
 */
export function EmailPreferencesCard() {
  const queryClient = useQueryClient();
  const prefs = useQuery({
    queryKey: key,
    queryFn: async () => unwrap(await browserApi.GET("/v1/me/notifications")),
  });
  const update = useMutation({
    mutationFn: async (body: NotificationPreference) =>
      unwrap(await browserApi.PUT("/v1/me/notifications", { body })),
    onSuccess: (data) => queryClient.setQueryData(key, data),
  });

  if (prefs.data && prefs.data.length === 0) return null;
  return (
    <Card>
      <CardHeader>
        <CardTitle>Email notifications</CardTitle>
        <CardDescription>
          Choose which updates reach your inbox. Security alerts, sign-in and billing emails are
          always sent.
        </CardDescription>
      </CardHeader>
      <CardContent className="grid gap-5">
        {prefs.isPending ? (
          <Skeleton className="h-12" />
        ) : prefs.isError ? (
          <p className="text-ui text-muted-foreground">Couldn&apos;t load your email settings.</p>
        ) : (
          prefs.data.map((p) => (
            <Field key={p.category} orientation="horizontal">
              <Switch
                id={`email-${p.category}`}
                checked={p.email}
                disabled={update.isPending}
                onCheckedChange={async (email) => {
                  try {
                    await update.mutateAsync({ category: p.category, email });
                    toast.success(
                      `${copy[p.category].title} emails turned ${email ? "on" : "off"}`,
                    );
                  } catch (err) {
                    toast.error(err instanceof Error ? err.message : "Couldn't save that.");
                  }
                }}
              />
              <FieldContent>
                <FieldLabel htmlFor={`email-${p.category}`}>{copy[p.category].title}</FieldLabel>
                <FieldDescription>{copy[p.category].description}</FieldDescription>
              </FieldContent>
            </Field>
          ))
        )}
      </CardContent>
    </Card>
  );
}
