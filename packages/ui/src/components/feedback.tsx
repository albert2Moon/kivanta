import { cva, type VariantProps } from "class-variance-authority";
import * as React from "react";

import { cn } from "../cn";

/**
 * Tags and counts only — never transaction status (use TransactionStatusBadge).
 * Colour is rationed: `success`/`destructive` for payment outcomes and blocking
 * states only, `test` for test mode only. Everything else is neutral.
 */
export const badgeVariants = cva(
  "inline-flex items-center gap-1.5 whitespace-nowrap rounded-md px-2 py-0.5 text-caption font-medium [&_svg]:size-3.5",
  {
    variants: {
      tone: {
        neutral: "bg-muted text-muted-foreground",
        success: "bg-success-soft text-success-soft-foreground",
        destructive: "bg-destructive-soft text-destructive-soft-foreground",
        test: "border border-test-border bg-test-soft text-test-soft-foreground",
      },
    },
    defaultVariants: { tone: "neutral" },
  },
);

export type Tone = NonNullable<VariantProps<typeof badgeVariants>["tone"]>;

export function Badge({
  tone,
  icon,
  className,
  children,
}: VariantProps<typeof badgeVariants> & {
  icon?: React.ReactNode;
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <span className={cn(badgeVariants({ tone }), className)}>
      {icon}
      {children}
    </span>
  );
}

/** The design system's test-mode label, shown beside page titles in test environments. */
export function TestDataLabel() {
  return (
    <span className="rounded-md border border-test-border bg-test-soft px-2 text-caption text-test-soft-foreground">
      Test data
    </span>
  );
}

/** Hatched gold band at the very top of the shell when the environment is test. */
export function TestBand() {
  return <div className="test-band" role="presentation" />;
}

type CalloutTone = "neutral" | "success" | "destructive";

const calloutTone: Record<CalloutTone, string> = {
  neutral: "border-border bg-card",
  success: "border-success/30 bg-success-soft",
  destructive: "border-destructive/30 bg-destructive-soft",
};

/** Alert. Non-payment warnings (pending verification, unavailable features) are neutral with an icon. */
export function Callout({
  tone = "neutral",
  title,
  icon,
  children,
  className,
}: {
  tone?: CalloutTone;
  title?: React.ReactNode;
  icon?: React.ReactNode;
  children?: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      role={tone === "destructive" ? "alert" : "note"}
      className={cn("flex gap-3 rounded-lg border px-4 py-3 text-ui", calloutTone[tone], className)}
    >
      {icon ? (
        <div className="mt-0.5 shrink-0 text-muted-foreground [&_svg]:size-4">{icon}</div>
      ) : null}
      <div className="min-w-0 text-foreground">
        {title ? <p className="font-medium">{title}</p> : null}
        {children ? (
          <div className={cn(title && "mt-0.5", "text-muted-foreground")}>{children}</div>
        ) : null}
      </div>
    </div>
  );
}

/** Empty states say what is missing and invite the next action. */
export function EmptyState({
  icon,
  title,
  description,
  action,
  className,
}: {
  icon?: React.ReactNode;
  title: string;
  description?: React.ReactNode;
  action?: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn("flex flex-col items-center justify-center px-6 py-12 text-center", className)}
    >
      {icon ? <div className="mb-3 text-muted-foreground [&_svg]:size-5">{icon}</div> : null}
      <h3 className="text-ui font-medium">{title}</h3>
      {description ? (
        <p className="mt-1 max-w-sm text-ui text-muted-foreground">{description}</p>
      ) : null}
      {action ? <div className="mt-4">{action}</div> : null}
    </div>
  );
}

export function ErrorState({
  title = "Something went wrong",
  description,
  onRetry,
}: {
  title?: string;
  description?: React.ReactNode;
  onRetry?: () => void;
}) {
  return (
    <div role="alert" className="flex flex-col items-center px-6 py-12 text-center">
      <h3 className="text-ui font-medium text-destructive">{title}</h3>
      {description ? (
        <p className="mt-1 max-w-sm text-ui text-muted-foreground">{description}</p>
      ) : null}
      {onRetry ? (
        <button
          type="button"
          onClick={onRetry}
          className="mt-4 text-ui font-medium text-primary underline-offset-4 hover:underline"
        >
          Try again
        </button>
      ) : null}
    </div>
  );
}
