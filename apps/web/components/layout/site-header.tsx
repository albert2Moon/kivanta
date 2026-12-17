"use client";

import { CircleHelp } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { usePathname } from "next/navigation";

import { ThemeToggle } from "@/components/layout/theme-toggle";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "@/components/ui/breadcrumb";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { SidebarTrigger } from "@/components/ui/sidebar";
import { type NavSection, navigation, sectionFor } from "@/lib/navigation";

/** dashboard-01 site header: sidebar trigger, breadcrumb (Organisation / Section), theme and help. */
export function SiteHeader({
  section,
  context,
  aside,
}: {
  section: NavSection;
  context: string;
  aside?: React.ReactNode;
}) {
  const pathname = usePathname();
  const root = navigation[section][0]!;
  const current = sectionFor(section, pathname);
  const deeper = current && pathname !== current.href;
  return (
    <header className="sticky top-0 z-20 flex h-16 shrink-0 items-center gap-2 border-b border-border bg-card px-4 lg:px-6">
      <SidebarTrigger className="-ml-1" />
      <Separator orientation="vertical" className="mx-2 data-[orientation=vertical]:h-4" />
      <Breadcrumb className="min-w-0">
        <BreadcrumbList>
          <BreadcrumbItem className="hidden truncate md:block">
            <BreadcrumbLink render={<Link href={root.href as Route} />}>{context}</BreadcrumbLink>
          </BreadcrumbItem>
          {current && current.href !== root.href ? (
            <>
              <BreadcrumbSeparator className="hidden md:block" />
              <BreadcrumbItem>
                {deeper ? (
                  <BreadcrumbLink render={<Link href={current.href as Route} />}>
                    {current.label}
                  </BreadcrumbLink>
                ) : (
                  <BreadcrumbPage>{current.label}</BreadcrumbPage>
                )}
              </BreadcrumbItem>
            </>
          ) : (
            <>
              <BreadcrumbSeparator className="hidden md:block" />
              <BreadcrumbItem>
                <BreadcrumbPage>{root.label}</BreadcrumbPage>
              </BreadcrumbItem>
            </>
          )}
          {deeper ? (
            <>
              <BreadcrumbSeparator />
              <BreadcrumbItem>
                <BreadcrumbPage>Details</BreadcrumbPage>
              </BreadcrumbItem>
            </>
          ) : null}
        </BreadcrumbList>
      </Breadcrumb>
      <div className="ml-auto flex items-center gap-2">
        {aside}
        <ThemeToggle />
        {section === "business" ? (
          <Button
            variant="ghost"
            size="icon"
            aria-label="Help"
            render={<Link href="/documentation" />}
            nativeButton={false}
          >
            <CircleHelp />
          </Button>
        ) : null}
      </div>
    </header>
  );
}
