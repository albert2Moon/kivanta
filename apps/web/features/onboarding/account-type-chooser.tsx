"use client";

import { Code2, Store } from "lucide-react";
import { useRouter } from "next/navigation";
import { toast } from "sonner";

import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { type AccountType, steps } from "@/features/onboarding/steps";
import { draftData, useOnboarding, useSaveOnboarding } from "@/features/onboarding/use-onboarding";

const options: {
  type: AccountType;
  title: string;
  description: string;
  icon: typeof Code2;
  points: string[];
}[] = [
  {
    type: "business",
    title: "I run a business",
    description: "Get paid by mobile money and keep customers updated, without writing code.",
    icon: Store,
    points: [
      "Payment links, QR codes and invoices",
      "Your team with the right access",
      "SMS and email to your customers",
    ],
  },
  {
    type: "developer",
    title: "I'm a developer",
    description: "Accept MTN and Airtel mobile money in your own app through the API.",
    icon: Code2,
    points: ["Several projects", "Test and live API keys", "Instant payment alerts to your server"],
  },
];

export function AccountTypeChooser() {
  const router = useRouter();
  const onboarding = useOnboarding();
  const save = useSaveOnboarding();

  const choose = async (type: AccountType) => {
    const record = onboarding.data;
    // Keep the draft when re-selecting the same type; start fresh otherwise.
    const data =
      record?.status === "in_progress" && record.account_type === type ? draftData(record) : {};
    try {
      await save.mutateAsync({ account_type: type, current_step: "profile", data });
      router.push(steps[type][0]!.href);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "Your choice couldn't be saved.");
    }
  };

  return (
    <div>
      <h1 className="text-title">How will you use Kivanta?</h1>
      <p className="mt-1 text-ui text-muted-foreground">
        This decides which dashboard you get. You can add another later.
      </p>
      <div className="mt-8 grid gap-4 sm:grid-cols-2">
        {options.map((o) => {
          const Icon = o.icon;
          return (
            <button
              key={o.type}
              type="button"
              disabled={save.isPending || onboarding.isLoading}
              onClick={() => choose(o.type)}
              className="rounded-xl text-left focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-60"
            >
              <Card className="h-full transition-colors hover:bg-accent">
                <CardHeader>
                  <Icon className="mb-2 size-5 text-muted-foreground" aria-hidden />
                  <CardTitle>{o.title}</CardTitle>
                  <CardDescription>{o.description}</CardDescription>
                </CardHeader>
                <CardContent>
                  <ul className="grid list-disc gap-1 pl-5 text-ui text-muted-foreground">
                    {o.points.map((p) => (
                      <li key={p}>{p}</li>
                    ))}
                  </ul>
                </CardContent>
              </Card>
            </button>
          );
        })}
      </div>
    </div>
  );
}
