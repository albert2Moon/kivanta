"use client";

import { FileCheck2, Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect } from "react";
import { toast } from "sonner";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardFooter,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Item, ItemContent, ItemGroup, ItemMedia, ItemTitle } from "@/components/ui/item";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { Stepper } from "@/features/onboarding/stepper";
import type { AccountType } from "@/features/onboarding/steps";
import { draftData, useOnboarding, useSaveOnboarding } from "@/features/onboarding/use-onboarding";

const documents: Record<AccountType, string[]> = {
  business: [
    "Certificate of registration (or business name registration)",
    "Tax Identification Number (TIN)",
    "National ID or passport of the authorised representative",
    "Proof of business address",
  ],
  developer: [
    "National ID or passport of the account owner",
    "Company registration documents, if you integrate on behalf of a company",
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
      toast.error(error instanceof Error ? error.message : "Your progress couldn't be saved.");
    }
  };

  return (
    <div className="grid gap-6">
      <Stepper type={type} current="verification" />
      <div>
        <h1 className="text-title">Verification</h1>
        <p className="mt-1 text-ui text-muted-foreground">
          {type === "business"
            ? "Your business must be verified before it can receive payments."
            : "Test mode needs no verification. Live API keys need a verified organisation."}
        </p>
      </div>
      <Card>
        <CardHeader>
          <CardTitle>Documents we&apos;ll ask for</CardTitle>
          <CardAction>
            <Badge variant="outline">Not started</Badge>
          </CardAction>
        </CardHeader>
        <CardContent className="grid gap-4">
          <ItemGroup>
            {documents[type].map((d) => (
              <Item key={d} size="sm">
                <ItemMedia>
                  <FileCheck2 className="size-4 text-muted-foreground" aria-hidden />
                </ItemMedia>
                <ItemContent>
                  <ItemTitle className="font-normal">{d}</ItemTitle>
                </ItemContent>
              </Item>
            ))}
          </ItemGroup>
          <Alert>
            <Info />
            <AlertTitle>Uploading documents isn&apos;t available yet</AlertTitle>
            <AlertDescription>
              Submissions open before payments launch. Nothing is approved automatically; the
              Kivanta team reviews every one.
            </AlertDescription>
          </Alert>
        </CardContent>
        <CardFooter className="justify-between border-t border-border pt-6">
          <Button variant="ghost" onClick={() => router.push("/onboarding/organization")}>
            Back
          </Button>
          <Button onClick={proceed} disabled={save.isPending}>
            {save.isPending ? <Spinner data-icon="inline-start" /> : null}
            Continue
          </Button>
        </CardFooter>
      </Card>
    </div>
  );
}
