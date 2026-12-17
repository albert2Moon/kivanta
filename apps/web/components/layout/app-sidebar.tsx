"use client";

import { useQueryClient } from "@tanstack/react-query";
import { Check, ChevronRight, ChevronsUpDown, LogOut } from "lucide-react";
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
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
} from "@/components/ui/sidebar";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { roleLabel } from "@/lib/format";
import { type NavItem, type NavSection, visibleItems } from "@/lib/navigation";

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
}

export function AppSidebar({
  section,
  permissions,
  user,
  organizations,
  activeOrganizationId,
  environment,
}: AppSidebarProps) {
  const items = visibleItems(section, permissions);
  const built = items.filter((i) => i.status === "available");
  const planned = items.filter((i) => i.status === "planned");

  return (
    <Sidebar collapsible="icon">
      <SidebarHeader className="h-16 justify-center border-b border-sidebar-border">
        {organizations && organizations.length > 0 ? (
          <OrganizationSwitcher
            organizations={organizations}
            activeId={activeOrganizationId}
            section={section}
          />
        ) : (
          <ControlHeader />
        )}
      </SidebarHeader>
      <SidebarContent>
        {environment ? <EnvironmentToggle environment={environment} /> : null}
        <SidebarGroup>
          <SidebarGroupContent>
            <NavLinks items={built} />
          </SidebarGroupContent>
        </SidebarGroup>
        {planned.length > 0 ? <ComingSoon items={planned} /> : null}
      </SidebarContent>
      <SidebarFooter className="border-t border-sidebar-border">
        <NavUser user={user} />
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  );
}

function NavLinks({ items }: { items: NavItem[] }) {
  const pathname = usePathname();
  const root = items[0]?.href;
  return (
    <SidebarMenu>
      {items.map((item) => {
        const active = item.href === root ? pathname === item.href : pathname.startsWith(item.href);
        const Icon = item.icon;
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
          </SidebarMenuItem>
        );
      })}
    </SidebarMenu>
  );
}

/** Unbuilt features: one collapsed, muted, non-clickable group. */
function ComingSoon({ items }: { items: NavItem[] }) {
  return (
    <Collapsible defaultOpen={false} className="group/soon">
      <SidebarGroup>
        <SidebarGroupLabel render={<CollapsibleTrigger />} className="cursor-pointer">
          Coming soon
          <ChevronRight
            className="ml-auto transition-transform group-data-[open]/soon:rotate-90"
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

/** shadcn team-switcher pattern: SidebarMenuButton + DropdownMenu. */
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
  const noun = section === "business" ? "Businesses" : "Organisations";
  return (
    <SidebarMenu>
      <SidebarMenuItem>
        <DropdownMenu>
          <DropdownMenuTrigger
            render={<SidebarMenuButton size="lg" className="data-popup-open:bg-sidebar-accent" />}
          >
            <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-sidebar-primary text-sidebar-primary-foreground">
              <LogoMark className="size-5" />
            </span>
            <span className="grid min-w-0 flex-1 text-left leading-tight">
              <span className="truncate text-ui font-medium">{active?.name}</span>
              <span className="truncate text-caption opacity-70">
                {active ? roleLabel(active.role) : null}
              </span>
            </span>
            <ChevronsUpDown className="ml-auto size-4 shrink-0 opacity-70" aria-hidden />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" className="min-w-56">
            <DropdownMenuGroup>
              <DropdownMenuLabel>{noun}</DropdownMenuLabel>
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

function ControlHeader() {
  return (
    <SidebarMenu>
      <SidebarMenuItem>
        <SidebarMenuButton size="lg" render={<Link href="/admin" />}>
          <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-sidebar-primary text-sidebar-primary-foreground">
            <LogoMark className="size-5" />
          </span>
          <span className="grid min-w-0 flex-1 text-left leading-tight">
            <span className="truncate text-ui font-medium">Kivanta Control</span>
          </span>
          <Badge variant="outline" className="border-sidebar-border text-sidebar-foreground">
            Admin
          </Badge>
        </SidebarMenuButton>
      </SidebarMenuItem>
    </SidebarMenu>
  );
}

/** Test / Live. Live stays disabled until the organisation is verified (the API enforces it). */
function EnvironmentToggle({ environment }: { environment: "test" | "live" }) {
  return (
    <SidebarGroup className="group-data-[collapsible=icon]:hidden">
      <SidebarGroupLabel>Environment</SidebarGroupLabel>
      <ToggleGroup
        value={[environment]}
        variant="outline"
        size="sm"
        className="w-full"
        aria-label="Environment"
      >
        <ToggleGroupItem
          value="test"
          className="flex-1 data-pressed:border-test-border data-pressed:bg-test-soft data-pressed:text-test-soft-foreground"
        >
          Test
        </ToggleGroupItem>
        <ToggleGroupItem
          value="live"
          disabled={environment !== "live"}
          title="Live access requires a verified organisation"
          className="flex-1"
        >
          Live
        </ToggleGroupItem>
      </ToggleGroup>
    </SidebarGroup>
  );
}

function NavUser({ user }: { user: { full_name: string; email: string } }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const logout = async () => {
    await fetch("/api/auth/logout", { method: "POST" });
    queryClient.clear();
    router.replace("/auth/login");
    router.refresh();
  };
  const initials = user.full_name
    .split(/\s+/)
    .map((p) => p.charAt(0))
    .slice(0, 2)
    .join("")
    .toUpperCase();
  return (
    <SidebarMenu>
      <SidebarMenuItem>
        <DropdownMenu>
          <DropdownMenuTrigger
            render={<SidebarMenuButton size="lg" className="data-popup-open:bg-sidebar-accent" />}
          >
            <Avatar className="size-8 rounded-full">
              <AvatarFallback className="bg-sidebar-accent text-caption font-medium text-sidebar-accent-foreground">
                {initials}
              </AvatarFallback>
            </Avatar>
            <span className="grid min-w-0 flex-1 text-left leading-tight">
              <span className="truncate text-ui font-medium">{user.full_name}</span>
              <span className="truncate text-caption opacity-70">{user.email}</span>
            </span>
            <ChevronsUpDown className="ml-auto size-4 shrink-0 opacity-70" aria-hidden />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" side="top" className="min-w-56">
            <DropdownMenuGroup>
              <DropdownMenuLabel>{user.email}</DropdownMenuLabel>
            </DropdownMenuGroup>
            <DropdownMenuSeparator />
            <DropdownMenuItem onClick={logout}>
              <LogOut aria-hidden /> Sign out
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </SidebarMenuItem>
    </SidebarMenu>
  );
}
