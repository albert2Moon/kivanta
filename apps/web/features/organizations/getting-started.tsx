import { CheckCircle2, Circle } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";

import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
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

export interface Step {
  title: string;
  done: boolean;
  description?: string;
  /** Shown only on the next step to do. */
  action?: { label: string; href: Route };
}

/**
 * Getting-started checklist. Done steps: green check, muted text (no strikethrough;
 * that is reserved for reversed amounts). The next step gets a button.
 */
export function GettingStarted({ steps }: { steps: Step[] }) {
  const done = steps.filter((s) => s.done).length;
  const next = steps.findIndex((s) => !s.done && s.action);
  return (
    <Card>
      <CardHeader>
        <CardTitle>Getting started</CardTitle>
        <CardDescription className="amount">
          {done} of {steps.length} done
        </CardDescription>
        <CardAction>
          <Progress
            value={(done / steps.length) * 100}
            aria-label="Setup progress"
            className="w-28"
          />
        </CardAction>
      </CardHeader>
      <CardContent>
        <ItemGroup>
          {steps.map((step, i) => (
            <div key={step.title}>
              {i > 0 ? <ItemSeparator /> : null}
              <Item size="sm">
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
                  {step.description && !step.done ? (
                    <ItemDescription>{step.description}</ItemDescription>
                  ) : null}
                </ItemContent>
                {i === next && step.action ? (
                  <ItemActions>
                    <Button
                      size="sm"
                      render={<Link href={step.action.href} />}
                      nativeButton={false}
                    >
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
