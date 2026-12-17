"use client";

import { Card, cn } from "@kivanta/ui";
import { Code2, Store } from "lucide-react";
import { useRouter } from "next/navigation";
import { toast } from "sonner";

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
    type: "developer",
    title: "I'm a developer",
    description: "Integrate Kivanta into your own applications through the API.",
    icon: Code2,
    points: ["Multiple projects", "Sandbox and live API keys", "Webhooks and notification APIs"],
  },
  {
    type: "business",
    title: "I run a business",
    description: "Accept payments and message customers from the dashboard — no code needed.",
    icon: Store,
    points: [
      "Payment links, QR codes and invoices",
      "Team members with roles",
      "Email and SMS to customers",
    ],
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
      toast.error(error instanceof Error ? error.message : "Could not save your choice.");
    }
  };

  return (
    <div>
      <h1 className="text-title">How will you use Kivanta?</h1>
      <p className="mt-1 text-ui text-muted-foreground">
        This decides which dashboard you get. You can add another organization later.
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
              className="text-left focus-visible:outline-none disabled:opacity-60 [&:focus-visible>div]:ring-2 [&:focus-visible>div]:ring-ring"
            >
              <Card className={cn("h-full p-6 transition-colors hover:bg-accent")}>
                <Icon className="size-5 text-muted-foreground" aria-hidden />
                <h2 className="mt-4 text-heading">{o.title}</h2>
                <p className="mt-1 text-ui text-muted-foreground">{o.description}</p>
                <ul className="mt-4 grid list-disc gap-1 pl-5 text-ui text-muted-foreground">
                  {o.points.map((p) => (
                    <li key={p}>{p}</li>
                  ))}
                </ul>
              </Card>
            </button>
          );
        })}
      </div>
    </div>
  );
}
