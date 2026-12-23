"use client";

import { useQueryClient } from "@tanstack/react-query";
import { Check, ChevronRight, ChevronsUpDown, LogOut, UserRound } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";

import { LogoMark } from "@/components/brand/logo";
import { Avatar, AvatarFallback } from "@/components/ui/avatar";
import { Badge } from "@/components/ui/badge";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
} from "@/components/ui/sidebar";
import { roleLabel } from "@/lib/format";
import { type NavItem, type NavSection, visibleItems } from "@/lib/navigation";
import { cn } from "@/lib/utils";

export interface ShellOrganization {
  id: string;
  name: string;
  role: string;
}

export interface AppSidebarProps {
  section: NavSection;
  permissions: string[];
  user: { full_name: string; email: string };
  organizations?: ShellOrganization[];
  activeOrganizationId?: string;
  environment?: "test" | "live";
  /** Counts shown beside navigation items, keyed by href (e.g. pending reviews). */
  badges?: Record<string, number>;
}

export function initials(name: string): string {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .map((p) => p.charAt(0))
    .slice(0, 2)
    .join("")
    .toUpperCase();
}

export function AppSidebar({
  section,
  permissions,
  user,
  organizations,
  activeOrganizationId,
  environment,
  badges,
}: AppSidebarProps) {
  const items = visibleItems(section, permissions);
  const built = items.filter((i) => i.status === "available");
  const planned = items.filter((i) => i.status === "planned");

  return (
    <Sidebar collapsible="icon">
      <SidebarHeader className="h-16 flex-row items-center justify-between border-b border-sidebar-border px-4 group-data-[collapsible=icon]:px-2">
        <Link
          href={(section === "admin" ? "/admin" : `/dashboard/${section}`) as Route}
          className="flex items-center gap-2.5 rounded-md focus-visible:ring-2 focus-visible:ring-sidebar-ring focus-visible:outline-none"
        >
          <LogoMark className="size-7 shrink-0" />
          <span className="text-body font-semibold group-data-[collapsible=icon]:hidden">
            Kivanta
          </span>
        </Link>
        {section === "admin" ? (
          <Badge
            variant="outline"
            className="border-sidebar-border text-sidebar-foreground group-data-[collapsible=icon]:hidden"
          >
            Control
          </Badge>
        ) : null}
      </SidebarHeader>
      <SidebarContent>
        {organizations && organizations.length > 0 ? (
          <SidebarGroup className="pb-0">
            <OrganizationSwitcher
              organizations={organizations}
              activeId={activeOrganizationId}
              section={section}
            />
            {environment ? <EnvironmentToggle environment={environment} /> : null}
          </SidebarGroup>
        ) : null}
        <SidebarGroup>
          <SidebarGroupContent>
            <NavLinks items={built} badges={badges} />
          </SidebarGroupContent>
        </SidebarGroup>
        {planned.length > 0 ? <ComingSoon items={planned} /> : null}
      </SidebarContent>
      <SidebarFooter className="border-t border-sidebar-border">
        <NavUser user={user} section={section} />
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}

function NavLinks({ items, badges }: { items: NavItem[]; badges?: Record<string, number> }) {
  const pathname = usePathname();
  const root = items[0]?.href;
  return (
    <SidebarMenu>
      {items.map((item) => {
        const active = item.href === root ? pathname === item.href : pathname.startsWith(item.href);
        const Icon = item.icon;
        const count = badges?.[item.href];
        return (
          <SidebarMenuItem key={item.href}>
            <SidebarMenuButton
              isActive={active}
              tooltip={item.label}
              render={<Link href={item.href as Route} />}
            >
              <Icon aria-hidden />
              <span>{item.label}</span>
            </SidebarMenuButton>
            {count ? (
              <SidebarMenuBadge
                className="amount rounded-md bg-sidebar-accent text-sidebar-accent-foreground"
                aria-label={`${count} waiting`}
              >
                {count}
              </SidebarMenuBadge>
            ) : null}
          </SidebarMenuItem>
        );
      })}
    </SidebarMenu>
  );
}

/** Unbuilt features: one collapsed, muted, non-clickable group with a count. */
function ComingSoon({ items }: { items: NavItem[] }) {
  return (
    <Collapsible defaultOpen={false} className="group/soon mt-auto border-t border-sidebar-border">
      <SidebarGroup>
        <SidebarGroupLabel render={<CollapsibleTrigger />} className="cursor-pointer">
          Coming soon
          <span className="amount ml-auto">{items.length}</span>
          <ChevronRight
            className="ml-1 transition-transform group-data-[open]/soon:rotate-90"
            aria-hidden
          />
        </SidebarGroupLabel>
        <CollapsibleContent>
          <SidebarGroupContent>
            <SidebarMenu>
              {items.map((item) => {
                const Icon = item.icon;
                return (
                  <SidebarMenuItem key={item.href}>
                    <SidebarMenuButton
                      render={<span />}
                      aria-disabled
                      tooltip={`${item.label} (not available yet)`}
                      className="cursor-default opacity-60 hover:bg-transparent hover:text-sidebar-foreground"
                    >
                      <Icon aria-hidden />
                      <span>{item.label}</span>
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                );
              })}
            </SidebarMenu>
          </SidebarGroupContent>
        </CollapsibleContent>
      </SidebarGroup>
    </Collapsible>
  );
}

/** shadcn team-switcher pattern, styled as the mockup's organisation card. */
function OrganizationSwitcher({
  organizations,
  activeId,
  section,
}: {
  organizations: ShellOrganization[];
  activeId?: string;
  section: NavSection;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const active = organizations.find((o) => o.id === activeId) ?? organizations[0];
  const select = async (id: string) => {
    await fetch("/api/active-organization", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ organization_id: id }),
    });
    queryClient.clear();
    router.refresh();
  };
  const kind = section === "business" ? "Business" : "Developer";
  return (
    <SidebarMenu>
      <SidebarMenuItem>
        <DropdownMenu>
          <DropdownMenuTrigger
            render={
              <SidebarMenuButton
                size="lg"
                className="h-auto rounded-lg border border-sidebar-border py-2 data-popup-open:bg-sidebar-accent group-data-[collapsible=icon]:border-0"
              />
            }
          >
            <Avatar className="size-8 rounded-md">
              <AvatarFallback className="rounded-md bg-sidebar-accent text-caption font-medium text-sidebar-accent-foreground">
                {initials(active?.name ?? "")}
              </AvatarFallback>
            </Avatar>
            <span className="grid min-w-0 flex-1 text-left leading-tight">
              <span className="truncate text-ui font-medium">{active?.name}</span>
              <span className="truncate text-caption opacity-70">
                {kind}, {active ? roleLabel(active.role) : null}
              </span>
            </span>
            <ChevronsUpDown className="ml-auto size-4 shrink-0 opacity-70" aria-hidden />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" className="min-w-56">
            <DropdownMenuGroup>
              <DropdownMenuLabel>
                {section === "business" ? "Businesses" : "Organisations"}
              </DropdownMenuLabel>
              {organizations.map((o) => (
                <DropdownMenuItem key={o.id} onClick={() => select(o.id)}>
                  <span className="flex-1 truncate">{o.name}</span>
                  {o.id === active?.id ? <Check aria-label="Current" /> : null}
                </DropdownMenuItem>
              ))}
            </DropdownMenuGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      </SidebarMenuItem>
    </SidebarMenu>
  );
}

/** Test / Live segmented control. Live stays disabled until the organisation is verified (the API enforces it). */
function EnvironmentToggle({ environment }: { environment: "test" | "live" }) {
  const option = "flex-1 rounded-md px-2 py-1 text-center text-ui";
  return (
    <div
      role="group"
      aria-label="Environment"
      className="mt-3 grid grid-cols-2 gap-1 rounded-lg bg-sidebar-accent p-1 group-data-[collapsible=icon]:hidden"
    >
      <span
        aria-current={environment === "test" ? "true" : undefined}
        className={cn(
          option,
          environment === "test" &&
            "border border-test-border bg-test-soft text-test-soft-foreground",
        )}
      >
        Test
      </span>
      <span
        aria-disabled={environment !== "live"}
        title={environment === "live" ? undefined : "Live access needs a verified organisation"}
        className={cn(
          option,
          environment === "live" ? "bg-sidebar text-sidebar-foreground" : "opacity-60",
        )}
      >
        Live
      </span>
    </div>
  );
}

function NavUser({
  user,
  section,
}: {
  user: { full_name: string; email: string };
  section: NavSection;
}) {
  const accountHref = (
    section === "admin" ? "/admin/account" : `/dashboard/${section}/account`
  ) as Route;
  const router = useRouter();
  const queryClient = useQueryClient();
  const logout = async () => {
    await fetch("/api/auth/logout", { method: "POST" });
    queryClient.clear();
    router.replace("/auth/login");
    router.refresh();
  };
  return (
    <SidebarMenu>
      <SidebarMenuItem>
        <DropdownMenu>
          <DropdownMenuTrigger
            render={<SidebarMenuButton size="lg" className="data-popup-open:bg-sidebar-accent" />}
          >
            <Avatar className="size-8 rounded-full">
              <AvatarFallback className="bg-sidebar-accent text-caption font-medium text-sidebar-accent-foreground">
                {initials(user.full_name)}
              </AvatarFallback>
            </Avatar>
            <span className="grid min-w-0 flex-1 text-left leading-tight">
              <span className="truncate text-ui font-medium">{user.full_name}</span>
              <span className="truncate text-caption opacity-70">{user.email}</span>
            </span>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" side="top" className="min-w-56">
            <DropdownMenuGroup>
              <DropdownMenuLabel>{user.email}</DropdownMenuLabel>
            </DropdownMenuGroup>
            <DropdownMenuSeparator />
            <DropdownMenuItem onClick={() => router.push(accountHref)}>
              <UserRound aria-hidden /> Account
            </DropdownMenuItem>
            <DropdownMenuItem onClick={logout}>
              <LogOut aria-hidden /> Sign out
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </SidebarMenuItem>
    </SidebarMenu>
  );
}
