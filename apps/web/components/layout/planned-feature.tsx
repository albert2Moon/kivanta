import { CircleDashed } from "lucide-react";
import { notFound } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Badge } from "@/components/ui/badge";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Item, ItemContent, ItemGroup, ItemMedia, ItemTitle } from "@/components/ui/item";
import { findNavItem } from "@/lib/navigation";

/**
 * Honest placeholder for a feature that is not built yet. These pages are not
 * linked from the navigation; they explain what is planned and never show
 * sample data.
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
        actions={<Badge variant="outline">Not available yet</Badge>}
      />
      <Empty className="border border-border">
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <Icon />
          </EmptyMedia>
          <EmptyTitle>{item.label} is coming soon</EmptyTitle>
          <EmptyDescription>
            Nothing here is simulated. This is what we&apos;re building:
          </EmptyDescription>
        </EmptyHeader>
        {item.planned?.length ? (
          <ItemGroup className="w-full max-w-md text-left">
            {item.planned.map((p) => (
              <Item key={p} size="sm">
                <ItemMedia>
                  <CircleDashed className="size-4 text-muted-foreground" aria-hidden />
                </ItemMedia>
                <ItemContent>
                  <ItemTitle className="font-normal">{p}</ItemTitle>
                </ItemContent>
              </Item>
            ))}
          </ItemGroup>
        ) : null}
      </Empty>
    </>
  );
}
