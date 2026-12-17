"use client";

import { ApiRequestError, unwrap } from "@kivanta/api-client";
import { useMutation } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { Stepper } from "@/features/onboarding/stepper";
import { type AccountType, stepForField, steps } from "@/features/onboarding/steps";
import { draftData, useOnboarding } from "@/features/onboarding/use-onboarding";
import { browserApi } from "@/lib/api/browser";

export function ReviewStep() {
  const router = useRouter();
  const onboarding = useOnboarding();
  const record = onboarding.data;
  const type = record?.status === "in_progress" ? (record.account_type as AccountType) : undefined;
  const [fieldErrors, setFieldErrors] = useState<{ field: string; message: string }[]>([]);

  const complete = useMutation({
    mutationFn: async () => unwrap(await browserApi.POST("/v1/onboarding/complete")),
    onSuccess: (result) => {
      router.replace(
        result.organization.kind === "business" ? "/dashboard/business" : "/dashboard/developer",
      );
      router.refresh();
    },
    onError: (error) => {
      if (error instanceof ApiRequestError) setFieldErrors(error.details);
    },
  });

  useEffect(() => {
    if (onboarding.isSuccess && !type && !complete.isSuccess) router.replace("/onboarding");
  }, [onboarding.isSuccess, type, complete.isSuccess, router]);

  if (!type) return <Skeleton className="h-96 w-full" />;
  const data = draftData(record);
  const dataSteps = steps[type].filter((s) => s.fields.length > 0);

  return (
    <div className="grid gap-6">
      <Stepper type={type} current="review" />
      <div>
        <h1 className="text-title">Review and finish</h1>
        <p className="mt-1 text-ui text-muted-foreground">
          Finishing creates your{" "}
          {type === "business" ? "business" : "developer organisation and first project"}.
          Verification stays pending until we review it.
        </p>
      </div>

      {complete.isError ? (
        <Alert variant="destructive">
          <AlertTitle>
            {fieldErrors.length ? "Some details need attention" : "Setup couldn't be completed"}
          </AlertTitle>
          <AlertDescription>
            {fieldErrors.length ? (
              <ul className="mt-1 grid gap-1">
                {fieldErrors.map((e) => {
                  const owner = stepForField(type, e.field);
                  const label =
                    owner?.fields.find((f) => `data.${f.name}` === e.field)?.label ?? e.field;
                  return (
                    <li key={e.field}>
                      {label}: {e.message}
                      {owner ? (
                        <>
                          {" "}
                          <Link
                            href={owner.href}
                            className="font-medium underline underline-offset-4"
                          >
                            Edit
                          </Link>
                        </>
                      ) : null}
                    </li>
                  );
                })}
              </ul>
            ) : (
              complete.error.message
            )}
          </AlertDescription>
        </Alert>
      ) : null}

      {dataSteps.map((s) => (
        <Card key={s.key}>
          <CardHeader>
            <CardTitle>{s.title}</CardTitle>
            <CardAction>
              <Button variant="link" render={<Link href={s.href} />} nativeButton={false}>
                Edit
              </Button>
            </CardAction>
          </CardHeader>
          <CardContent>
            <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2">
              {s.fields.map((f) => (
                <div key={f.name}>
                  <dt className="text-caption text-muted-foreground">{f.label}</dt>
                  <dd className="mt-0.5 text-ui break-words">
                    {f.options?.find((o) => o.value === data[f.name])?.label ??
                      (data[f.name] || <span className="text-destructive">Missing</span>)}
                  </dd>
                </div>
              ))}
            </dl>
          </CardContent>
        </Card>
      ))}

      <div className="flex justify-between">
        <Button variant="ghost" onClick={() => router.push("/onboarding/verification")}>
          Back
        </Button>
        <Button onClick={() => complete.mutate()} disabled={complete.isPending}>
          {complete.isPending ? <Spinner data-icon="inline-start" /> : null}
          Finish setup
        </Button>
      </div>
    </div>
  );
}
