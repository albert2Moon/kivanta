"use client";

import { ApiRequestError, unwrap } from "@kivanta/api-client";
import { Button, Callout, Card, CardBody, CardHeader, Skeleton } from "@kivanta/ui";
import { useMutation } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";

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
          Finishing creates your {type === "business" ? "business" : "developer organization"}
          {type === "developer" ? " and your first project" : ""}. Verification stays pending until
          reviewed.
        </p>
      </div>

      {complete.isError ? (
        <Callout
          tone="destructive"
          title={
            fieldErrors.length ? "Some details need attention" : "Setup could not be completed"
          }
        >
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
                        {" — "}
                        <Link
                          href={owner.href}
                          className="font-medium text-primary underline-offset-4 hover:underline"
                        >
                          edit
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
        </Callout>
      ) : null}

      {dataSteps.map((s) => (
        <Card key={s.key}>
          <CardHeader
            title={s.title}
            actions={
              <Link
                href={s.href}
                className="text-ui font-medium text-primary underline-offset-4 hover:underline"
              >
                Edit
              </Link>
            }
          />
          <CardBody>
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
          </CardBody>
        </Card>
      ))}

      <div className="flex justify-between">
        <Button variant="ghost" onClick={() => router.push("/onboarding/verification")}>
          Back
        </Button>
        <Button onClick={() => complete.mutate()} loading={complete.isPending}>
          Finish setup
        </Button>
      </div>
    </div>
  );
}
