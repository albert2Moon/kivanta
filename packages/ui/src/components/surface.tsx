import * as React from "react";

import { cn } from "../cn";

/** Cards are for real objects (a project, a payment link). rounded-xl, border, no shadow. */
export function Card({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      className={cn("rounded-xl border border-border bg-card text-card-foreground", className)}
      {...props}
    />
  );
}

export function CardHeader({
  title,
  description,
  actions,
  className,
}: {
  title: React.ReactNode;
  description?: React.ReactNode;
  actions?: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "flex flex-wrap items-start justify-between gap-3 border-b border-border px-5 py-4",
        className,
      )}
    >
      <div className="min-w-0">
        <h2 className="text-heading">{title}</h2>
        {description ? <p className="mt-0.5 text-ui text-muted-foreground">{description}</p> : null}
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-2">{actions}</div> : null}
    </div>
  );
}

export function CardBody({ className, ...props }: React.HTMLAttributes<HTMLDivElement>) {
  return <div className={cn("p-5", className)} {...props} />;
}

export function Separator({ className }: { className?: string }) {
  return <hr className={cn("border-border", className)} />;
}

export function Skeleton({ className }: { className?: string }) {
  return (
    <div
      aria-hidden
      className={cn("animate-pulse rounded-md bg-muted motion-reduce:animate-none", className)}
    />
  );
}

/** Page title (text-title) with optional label beside it (e.g. the "Test data" label). */
export function PageHeader({
  title,
  description,
  actions,
  label,
}: {
  title: string;
  description?: React.ReactNode;
  actions?: React.ReactNode;
  label?: React.ReactNode;
}) {
  return (
    <div className="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="text-title">{title}</h1>
          {label}
        </div>
        {description ? (
          <p className="mt-1 max-w-prose text-ui text-muted-foreground">{description}</p>
        ) : null}
      </div>
      {actions ? <div className="flex items-center gap-2">{actions}</div> : null}
    </div>
  );
}

export interface StatItem {
  label: string;
  /** `null` when the metric does not exist yet: renders "—" and the reason, never a made-up figure. */
  value: React.ReactNode | null;
  unavailableReason?: string;
  footnote?: React.ReactNode;
}

/** KPI row: figures in one row separated by vertical dividers, not one card each. */
export function StatRow({ items, className }: { items: StatItem[]; className?: string }) {
  const cols: Record<number, string> = {
    1: "sm:grid-cols-1",
    2: "sm:grid-cols-2",
    3: "sm:grid-cols-3",
    4: "sm:grid-cols-2 lg:grid-cols-4",
  };
  return (
    <dl
      className={cn(
        "grid rounded-xl border border-border bg-card",
        cols[items.length] ?? "sm:grid-cols-3",
        className,
      )}
    >
      {items.map((item, i) => (
        <div
          key={item.label}
          className={cn("px-5 py-4", i > 0 && "border-t border-border sm:border-t-0 sm:border-l")}
        >
          <dt className="text-caption text-muted-foreground">{item.label}</dt>
          <dd className="amount mt-1 text-display">{item.value ?? "—"}</dd>
          {item.value === null && item.unavailableReason ? (
            <p className="mt-1 text-caption text-muted-foreground">{item.unavailableReason}</p>
          ) : item.footnote ? (
            <div className="mt-1 text-caption text-muted-foreground">{item.footnote}</div>
          ) : null}
        </div>
      ))}
    </dl>
  );
}
