import { Badge, Card, CardBody, PageHeader, TestDataLabel } from "@kivanta/ui";
import { CircleDashed } from "lucide-react";
import { notFound } from "next/navigation";

import { findNavItem } from "@/lib/navigation";

/**
 * Honest placeholder for a navigation entry whose backend does not exist yet.
 * Shows what is planned; never shows sample or fabricated data.
 */
export function PlannedFeature({ href }: { href: string }) {
  const item = findNavItem(href);
  if (!item) notFound();
  const Icon = item.icon;
  return (
    <>
      <PageHeader
        title={item.label}
        description={item.summary}
        label={href.startsWith("/dashboard/developer") ? <TestDataLabel /> : undefined}
        actions={<Badge icon={<CircleDashed aria-hidden />}>Not available yet</Badge>}
      />
      <Card>
        <CardBody className="flex flex-col gap-6 py-8 sm:flex-row">
          <Icon className="size-5 shrink-0 text-muted-foreground" aria-hidden />
          <div className="min-w-0">
            <h2 className="text-heading">This area is under development</h2>
            <p className="mt-1 max-w-prose text-ui text-muted-foreground">
              There is no data to show because this capability has not been built yet. Nothing on
              this page is simulated.
            </p>
            {item.planned?.length ? (
              <>
                <h3 className="mt-5 text-ui font-medium">Planned</h3>
                <ul className="mt-2 grid gap-1.5">
                  {item.planned.map((p) => (
                    <li key={p} className="flex items-start gap-2 text-ui">
                      <CircleDashed
                        className="mt-0.5 size-4 shrink-0 text-muted-foreground"
                        aria-hidden
                      />
                      {p}
                    </li>
                  ))}
                </ul>
              </>
            ) : null}
          </div>
        </CardBody>
      </Card>
    </>
  );
}
