"use client";

import { Badge, Button, Callout, Card, CardBody, Skeleton } from "@kivanta/ui";
import { FileCheck2, ShieldCheck } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect } from "react";
import { toast } from "sonner";

import { Stepper } from "@/features/onboarding/stepper";
import type { AccountType } from "@/features/onboarding/steps";
import { draftData, useOnboarding, useSaveOnboarding } from "@/features/onboarding/use-onboarding";

const documents: Record<AccountType, string[]> = {
  business: [
    "Certificate of registration (or business name registration)",
    "Tax Identification Number (TIN)",
    "National ID or passport of the authorized representative",
    "Proof of business address",
  ],
  developer: [
    "National ID or passport of the account owner",
    "Company registration documents, if integrating on behalf of a company",
  ],
};

export function VerificationStep() {
  const router = useRouter();
  const onboarding = useOnboarding();
  const save = useSaveOnboarding();
  const record = onboarding.data;
  const type = record?.status === "in_progress" ? (record.account_type as AccountType) : undefined;

  useEffect(() => {
    if (onboarding.isSuccess && !type) router.replace("/onboarding/account-type");
  }, [onboarding.isSuccess, type, router]);

  if (!type) return <Skeleton className="h-96 w-full" />;

  const proceed = async () => {
    try {
      await save.mutateAsync({
        account_type: type,
        current_step: "review",
        data: draftData(record),
      });
      router.push("/onboarding/complete");
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "Could not save your progress.");
    }
  };

  return (
    <div className="grid gap-6">
      <Stepper type={type} current="verification" />
      <div>
        <h1 className="text-title">Verification</h1>
        <p className="mt-1 text-ui text-muted-foreground">
          {type === "business"
            ? "Businesses must be verified before they can accept live payments."
            : "Sandbox access needs no verification. Live API keys require a verified organization."}
        </p>
      </div>
      <Card>
        <CardBody className="grid gap-5">
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-2 text-ui font-medium">
              <ShieldCheck className="size-4 text-muted-foreground" aria-hidden /> Your verification
              status
            </div>
            <Badge tone="neutral">Not started</Badge>
          </div>
          <div>
            <h2 className="text-ui font-medium">Documents we will ask for</h2>
            <ul className="mt-2 grid gap-1.5 text-ui text-muted-foreground">
              {documents[type].map((d) => (
                <li key={d} className="flex gap-2">
                  <FileCheck2 className="mt-0.5 size-4 shrink-0" aria-hidden /> {d}
                </li>
              ))}
            </ul>
          </div>
          <Callout tone="neutral" title="Document upload is not available yet">
            Verification submissions open before live payments launch. Your account will show its
            verification status in the dashboard; nothing is approved automatically — every
            submission is reviewed by the Kivanta team.
          </Callout>
          <div className="flex justify-between border-t border-border pt-5">
            <Button variant="ghost" onClick={() => router.push("/onboarding/organization")}>
              Back
            </Button>
            <Button onClick={proceed} loading={save.isPending}>
              Continue
            </Button>
          </div>
        </CardBody>
      </Card>
    </div>
  );
}
