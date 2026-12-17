"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import {
  Button,
  Card,
  CardBody,
  ErrorState,
  Field,
  Input,
  Select,
  Skeleton,
  Textarea,
} from "@kivanta/ui";
import { useRouter } from "next/navigation";
import { useEffect } from "react";
import { type Resolver, useForm } from "react-hook-form";
import { toast } from "sonner";

import { Stepper } from "@/features/onboarding/stepper";
import {
  type AccountType,
  type StepKey,
  nextStep,
  schemaFor,
  steps,
} from "@/features/onboarding/steps";
import { draftData, useOnboarding, useSaveOnboarding } from "@/features/onboarding/use-onboarding";
import { formatUgPhone } from "@/lib/phone";

/**
 * One onboarding step. Loads the saved draft, validates this step's fields and
 * saves progress (merged into the draft) before moving on.
 */
export function OnboardingStep({
  step,
  expectedType,
}: {
  step: StepKey;
  expectedType?: AccountType;
}) {
  const router = useRouter();
  const onboarding = useOnboarding();
  const record = onboarding.data;
  const type = (record?.status === "in_progress" ? record.account_type : undefined) as
    AccountType | undefined;

  useEffect(() => {
    if (onboarding.isSuccess && (!type || (expectedType && type !== expectedType))) {
      router.replace("/onboarding/account-type");
    }
  }, [onboarding.isSuccess, type, expectedType, router]);

  if (onboarding.isError)
    return (
      <ErrorState
        description="Your onboarding progress could not be loaded."
        onRetry={() => onboarding.refetch()}
      />
    );
  if (!type) return <StepSkeleton />;
  return <StepForm key={`${type}-${step}`} type={type} step={step} initial={draftData(record)} />;
}

function StepForm({
  type,
  step,
  initial,
}: {
  type: AccountType;
  step: StepKey;
  initial: Record<string, string>;
}) {
  const router = useRouter();
  const save = useSaveOnboarding();
  const def = steps[type].find((s) => s.key === step)!;
  const following = nextStep(type, step);
  const previous = steps[type][steps[type].findIndex((s) => s.key === step) - 1];

  const defaults = Object.fromEntries(
    def.fields.map((f) => [f.name, initial[f.name] ?? (f.name === "country_code" ? "UG" : "")]),
  );
  // The schema is built from field definitions at runtime, so its type is widened here.
  const resolver = zodResolver(schemaFor(def.fields)) as unknown as Resolver<
    Record<string, string>
  >;
  const form = useForm<Record<string, string>>({ resolver, defaultValues: defaults });
  const { errors } = form.formState;

  const onSubmit = form.handleSubmit(async (values) => {
    if (!following) return;
    try {
      await save.mutateAsync({
        account_type: type,
        current_step: following.key,
        data: { ...initial, ...values },
      });
      router.push(following.href);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "Could not save your progress.");
    }
  });

  return (
    <div className="grid gap-6">
      <Stepper type={type} current={step} />
      <div>
        <h1 className="text-title">{def.title}</h1>
        <p className="mt-1 text-ui text-muted-foreground">{def.description}</p>
      </div>
      <Card>
        <CardBody>
          <form onSubmit={onSubmit} noValidate className="grid gap-5">
            {def.fields.map((f) => {
              const error = errors[f.name]?.message as string | undefined;
              const registered = form.register(f.name, {
                // Normalise Ugandan numbers on blur; other countries are left as typed.
                onBlur:
                  f.type === "tel"
                    ? (e: React.FocusEvent<HTMLInputElement>) => {
                        const formatted = formatUgPhone(e.target.value);
                        if (formatted) form.setValue(f.name, formatted, { shouldValidate: true });
                      }
                    : undefined,
              });
              const common = {
                id: f.name,
                "aria-invalid": !!error,
                autoComplete: f.autoComplete,
                ...registered,
              };
              return (
                <Field key={f.name} label={f.label} htmlFor={f.name} hint={f.hint} error={error}>
                  {f.type === "textarea" ? (
                    <Textarea {...common} rows={3} maxLength={f.max} />
                  ) : f.type === "select" ? (
                    <Select {...common}>
                      <option value="">Select…</option>
                      {f.options?.map((o) => (
                        <option key={o.value} value={o.value}>
                          {o.label}
                        </option>
                      ))}
                    </Select>
                  ) : (
                    <Input {...common} type={f.type} maxLength={f.max} />
                  )}
                </Field>
              );
            })}
            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border pt-5">
              <Button
                variant="ghost"
                onClick={() => router.push(previous ? previous.href : "/onboarding/account-type")}
              >
                Back
              </Button>
              <div className="flex items-center gap-3">
                <span className="hidden text-caption text-muted-foreground sm:inline">
                  Progress is saved when you continue.
                </span>
                <Button type="submit" loading={save.isPending}>
                  Continue
                </Button>
              </div>
            </div>
          </form>
        </CardBody>
      </Card>
    </div>
  );
}

function StepSkeleton() {
  return (
    <div className="grid gap-6" aria-busy>
      <Skeleton className="h-5 w-72" />
      <Skeleton className="h-8 w-56" />
      <Skeleton className="h-72 w-full" />
    </div>
  );
}
