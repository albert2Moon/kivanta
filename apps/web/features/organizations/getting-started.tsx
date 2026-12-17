import { CheckCircle2, Circle } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";

import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemGroup,
  ItemMedia,
  ItemSeparator,
  ItemTitle,
} from "@/components/ui/item";
import { Progress } from "@/components/ui/progress";

export interface Step {
  title: string;
  done: boolean;
  description?: string;
  /** Shown only on the next step to do. */
  action?: { label: string; href: Route };
}

/**
 * Checklist (mockup: title with "2 of 5 done", a full-width progress bar, then
 * rows). Done steps: green check and muted text, never strikethrough. The next
 * step gets a button.
 */
export function GettingStarted({
  title = "Getting started",
  steps,
}: {
  title?: string;
  steps: Step[];
}) {
  const done = steps.filter((s) => s.done).length;
  const next = steps.findIndex((s) => !s.done && s.action);
  return (
    <Card>
      <CardHeader className="gap-3">
        <div className="flex items-baseline justify-between gap-3">
          <CardTitle>{title}</CardTitle>
          <span className="amount text-ui text-muted-foreground">
            {done} of {steps.length} done
          </span>
        </div>
        <Progress value={(done / steps.length) * 100} aria-label="Setup progress" />
      </CardHeader>
      <CardContent>
        <ItemGroup className="gap-0">
          {steps.map((step, i) => (
            <div key={step.title}>
              {i > 0 ? <ItemSeparator /> : null}
              <Item size="sm" className="px-0">
                <ItemMedia>
                  {step.done ? (
                    <CheckCircle2 className="size-5 text-success" aria-label="Done" />
                  ) : (
                    <Circle className="size-5 text-muted-foreground" aria-label="Not done" />
                  )}
                </ItemMedia>
                <ItemContent>
                  <ItemTitle
                    className={step.done ? "font-normal text-muted-foreground" : undefined}
                  >
                    {step.title}
                  </ItemTitle>
                  {step.description && !step.done && i === next ? (
                    <ItemDescription>{step.description}</ItemDescription>
                  ) : null}
                </ItemContent>
                {i === next && step.action ? (
                  <ItemActions>
                    <Button render={<Link href={step.action.href} />} nativeButton={false}>
                      {step.action.label}
                    </Button>
                  </ItemActions>
                ) : null}
              </Item>
            </div>
          ))}
        </ItemGroup>
      </CardContent>
    </Card>
  );
}
