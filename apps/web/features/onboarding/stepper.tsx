"use client";

import { cn } from "@/lib/utils";
import { Check } from "lucide-react";

import { steps, type AccountType, type StepKey } from "@/features/onboarding/steps";

export function Stepper({ type, current }: { type: AccountType; current: StepKey }) {
  const list = steps[type];
  const currentIndex = list.findIndex((s) => s.key === current);
  return (
    <ol
      className="flex flex-wrap items-center gap-x-2 gap-y-2 text-caption"
      aria-label="Onboarding progress"
    >
      {list.map((s, i) => {
        const done = i < currentIndex;
        const active = i === currentIndex;
        return (
          <li
            key={s.key}
            className="flex items-center gap-2"
            aria-current={active ? "step" : undefined}
          >
            <span
              className={cn(
                "flex size-5 items-center justify-center rounded-full border text-caption font-semibold",
                done && "border-primary bg-primary text-primary-foreground",
                active && "border-primary text-primary",
                !done && !active && "border-border text-muted-foreground",
              )}
            >
              {done ? <Check className="size-3" aria-hidden /> : i + 1}
            </span>
            <span
              className={cn("font-medium", active ? "text-foreground" : "text-muted-foreground")}
            >
              {s.label}
            </span>
            {i < list.length - 1 ? (
              <span aria-hidden className="mx-1 h-px w-4 bg-border sm:w-8" />
            ) : null}
          </li>
        );
      })}
    </ol>
  );
}
