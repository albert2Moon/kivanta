import { Badge, buttonVariants, cn } from "@kivanta/ui";
import { CircleCheck, CircleDashed, type LucideIcon } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";

/** Every capability on the public site is labelled with its real status (neutral, icon + word). */
export type Availability = "early-access" | "planned";

export function AvailabilityBadge({ status }: { status: Availability }) {
  return status === "early-access" ? (
    <Badge icon={<CircleCheck aria-hidden />}>Available in early access</Badge>
  ) : (
    <Badge icon={<CircleDashed aria-hidden />}>Planned</Badge>
  );
}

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
      className={cn("border-t border-border py-16 sm:py-20", className)}
    >
      <div className="mx-auto max-w-6xl px-6 lg:px-8">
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
    <div className="mx-auto max-w-6xl px-6 pt-16 pb-12 sm:pt-20 lg:px-8">
      <h1 className="max-w-prose text-display">{title}</h1>
      <p className="mt-4 max-w-prose text-body text-muted-foreground">{description}</p>
      {children ? <div className="mt-8 flex flex-wrap gap-3">{children}</div> : null}
    </div>
  );
}

export function CtaLink({
  href,
  children,
  variant = "primary",
}: {
  href: Route;
  children: React.ReactNode;
  variant?: "primary" | "outline";
}) {
  return (
    <Link href={href} className={buttonVariants({ variant, size: "lg" })}>
      {children}
    </Link>
  );
}

export function Prose({ children }: { children: React.ReactNode }) {
  return (
    <div className="mx-auto max-w-prose px-6 pb-20 text-body lg:px-8 [&_h2]:mt-10 [&_h2]:text-heading [&_li]:mt-1.5 [&_p]:mt-3 [&_p]:text-muted-foreground [&_ul]:mt-3 [&_ul]:list-disc [&_ul]:pl-5 [&_ul]:text-muted-foreground">
      {children}
    </div>
  );
}
