import { CircleCheck, CircleDashed, type LucideIcon } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

/** Used on the developer pages, where precise availability matters. */
export type Availability = "early-access" | "planned";

export function AvailabilityBadge({ status }: { status: Availability }) {
  return status === "early-access" ? (
    <Badge variant="outline">
      <CircleCheck aria-hidden /> Available now
    </Badge>
  ) : (
    <Badge variant="outline">
      <CircleDashed aria-hidden /> In development
    </Badge>
  );
}

/** "Preview, in development": for examples of features that aren't live. */
export function PreviewBadge({ className }: { className?: string }) {
  return (
    <Badge variant="outline" className={className}>
      <CircleDashed aria-hidden /> Preview, in development
    </Badge>
  );
}

export const container = "mx-auto max-w-6xl px-6 lg:px-8";

export function Section({
  id,
  title,
  description,
  children,
  className,
}: {
  id?: string;
  title: string;
  description?: React.ReactNode;
  children?: React.ReactNode;
  className?: string;
}) {
  return (
    <section
      id={id}
      aria-labelledby={id ? `${id}-title` : undefined}
      className={cn("scroll-mt-20 border-t border-border py-16 sm:py-20", className)}
    >
      <div className={container}>
        <div className="max-w-prose">
          <h2 id={id ? `${id}-title` : undefined} className="text-title">
            {title}
          </h2>
          {description ? (
            <p className="mt-3 text-body text-muted-foreground">{description}</p>
          ) : null}
        </div>
        {children ? <div className="mt-10">{children}</div> : null}
      </div>
    </section>
  );
}

export interface Feature {
  icon: LucideIcon;
  title: string;
  description: string;
  status?: Availability;
}

/** A plain list with dividers — not a grid of identical cards. */
export function FeatureGrid({ features, columns = 3 }: { features: Feature[]; columns?: 2 | 3 }) {
  return (
    <ul className={cn("grid gap-x-10 gap-y-8 sm:grid-cols-2", columns === 3 && "lg:grid-cols-3")}>
      {features.map((f) => {
        const Icon = f.icon;
        return (
          <li key={f.title} className="border-t border-border pt-5">
            <div className="flex items-center justify-between gap-3">
              <Icon className="size-5 text-muted-foreground" aria-hidden />
              {f.status ? <AvailabilityBadge status={f.status} /> : null}
            </div>
            <h3 className="mt-4 text-heading">{f.title}</h3>
            <p className="mt-1.5 text-body text-muted-foreground">{f.description}</p>
          </li>
        );
      })}
    </ul>
  );
}

/**
 * Page hero. Headings drop one step on small phones so they stay within three
 * lines at 375px; the bottom padding keeps any footnote clear of the next
 * section's divider.
 */
export function PageHero({
  title,
  description,
  children,
}: {
  title: string;
  description: string;
  children?: React.ReactNode;
}) {
  return (
    <div className={`${container} pt-12 pb-14 sm:pt-20 sm:pb-16`}>
      <h1 className="max-w-prose text-title sm:text-display">{title}</h1>
      <p className="mt-4 max-w-prose text-body text-muted-foreground">{description}</p>
      {children ? <div className="mt-8 flex flex-wrap gap-3">{children}</div> : null}
    </div>
  );
}

export function CtaLink({
  href,
  children,
  variant = "default",
  className,
}: {
  href: Route;
  children: React.ReactNode;
  variant?: "default" | "outline";
  className?: string;
}) {
  return (
    <Button
      size="lg"
      variant={variant}
      className={cn("h-11 px-5", className)}
      render={<Link href={href} />}
      nativeButton={false}
    >
      {children}
    </Button>
  );
}

/** The closing call to action at the end of every product page. */
export function ClosingCta({
  title = "Start accepting mobile money",
  description = "Create your account and add your business details. Payments open once MTN and Airtel certification is complete, and we'll email you when they do.",
}: {
  title?: string;
  description?: string;
}) {
  return (
    <section aria-labelledby="closing-title" className="border-t border-border py-16 sm:py-20">
      <div className={`${container} grid gap-6 md:grid-cols-[1fr_auto] md:items-center`}>
        <div className="max-w-prose">
          <h2 id="closing-title" className="text-title">
            {title}
          </h2>
          <p className="mt-3 text-body text-muted-foreground">{description}</p>
        </div>
        <div className="flex flex-wrap gap-3">
          <CtaLink href="/auth/register">Get early access</CtaLink>
          <CtaLink href="/contact" variant="outline">
            Talk to us
          </CtaLink>
        </div>
      </div>
    </section>
  );
}

export function Prose({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <div
      className={cn(
        "mx-auto max-w-prose px-6 pb-20 text-body lg:px-8 [&_h2]:mt-10 [&_h2]:text-heading [&_li]:mt-1.5 [&_p]:mt-3 [&_p]:text-muted-foreground [&_ul]:mt-3 [&_ul]:list-disc [&_ul]:pl-5 [&_ul]:text-muted-foreground",
        className,
      )}
    >
      {children}
    </div>
  );
}

/** The early-access line, used once, on the home page. */
export function EarlyAccessNote({ className }: { className?: string }) {
  return (
    <p className={cn("text-ui text-muted-foreground", className)}>
      Early access. Launching first in Uganda.
    </p>
  );
}

/**
 * Dark code surface (design system: code blocks stay dark in light mode).
 * Long lines scroll sideways; a fade on the right edge shows there is more.
 */
export function CodeBlock({ children, className }: { children: string; className?: string }) {
  return (
    <div className={cn("relative min-w-0", className)}>
      <pre
        tabIndex={0}
        className="overflow-x-auto rounded-lg bg-graphite-900 p-5 pr-10 font-mono text-code text-graphite-100 outline-none focus-visible:ring-3 focus-visible:ring-ring"
      >
        <code>{children}</code>
      </pre>
      <span
        aria-hidden
        className="pointer-events-none absolute inset-y-0 right-0 w-10 rounded-r-lg bg-linear-to-l from-graphite-900 to-transparent"
      />
    </div>
  );
}

export function CodePanel({
  title,
  method,
  preview,
  children,
}: {
  title: string;
  method?: string;
  /** Marks the example as a preview of something in development. */
  preview?: boolean;
  children: string;
}) {
  return (
    <div className="min-w-0">
      <div className="flex flex-wrap items-center justify-between gap-3 pb-3">
        <span className="text-ui font-medium">{title}</span>
        <span className="flex items-center gap-2">
          {preview ? <PreviewBadge /> : null}
          {method ? (
            <Badge variant="outline" className="font-mono">
              {method}
            </Badge>
          ) : null}
        </span>
      </div>
      <CodeBlock>{children}</CodeBlock>
    </div>
  );
}

/** The collection-request preview used on Home and Developers. */
export const collectionRequestExample = `POST /v1/payments
Authorization: Bearer kv_test_...
Idempotency-Key: order-1042

{
  "amount_minor": 45000,
  "currency": "UGX",
  "phone": "+256772418093",
  "provider": "mtn_momo_ug",
  "description": "Order 1042: school shoes"
}`;
