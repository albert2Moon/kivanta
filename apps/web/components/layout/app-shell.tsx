"use client";

import {
  Badge,
  Button,
  MenuContent,
  MenuItem,
  MenuLabel,
  MenuRoot,
  MenuSeparator,
  MenuTrigger,
  TestBand,
  cn,
} from "@kivanta/ui";
import { useQueryClient } from "@tanstack/react-query";
import { Check, ChevronsUpDown, LogOut, Menu, X } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useState } from "react";

import { Logo } from "@/components/brand/logo";
import { ThemeToggle } from "@/components/layout/theme-toggle";
import { roleLabel } from "@/lib/format";
import { type NavSection, visibleItems } from "@/lib/navigation";

export interface ShellOrganization {
  id: string;
  name: string;
  role: string;
}

interface AppShellProps {
  section: NavSection;
  /** Permissions computed by the API; used only to hide irrelevant navigation. */
  permissions: string[];
  user: { full_name: string; email: string };
  organizations?: ShellOrganization[];
  activeOrganizationId?: string;
  badge?: string;
  /**
   * Developer workspace environment. `test` renders the gold test band. Live is
   * shown as unavailable until the organization is verified.
   */
  environment?: "test" | "live";
  children: React.ReactNode;
}

export function AppShell({
  section,
  permissions,
  user,
  organizations,
  activeOrganizationId,
  badge,
  environment,
  children,
}: AppShellProps) {
  const [mobileOpen, setMobileOpen] = useState(false);
  const items = visibleItems(section, permissions);

  const sidebar = (
    <div className="flex h-full flex-col">
      <div className="flex h-14 items-center justify-between gap-2 px-4">
        <Logo />
        {badge ? <Badge>{badge}</Badge> : null}
      </div>
      {organizations && organizations.length > 0 ? (
        <div className="grid gap-2 px-3 pb-3">
          <OrganizationSwitcher organizations={organizations} activeId={activeOrganizationId} />
          {environment ? <EnvironmentIndicator environment={environment} /> : null}
        </div>
      ) : null}
      <SidebarNav items={items} onNavigate={() => setMobileOpen(false)} />
      <div className="border-t border-sidebar-border p-3">
        <UserMenu user={user} />
      </div>
    </div>
  );

  return (
    <div className={cn("min-h-dvh", section === "admin" && "theme-control")}>
      {environment === "test" ? (
        <div className="sticky top-0 z-30">
          <TestBand />
        </div>
      ) : null}
      <div className="lg:grid lg:grid-cols-[15rem_1fr]">
        <aside className="sticky top-0 hidden h-dvh border-r border-sidebar-border bg-sidebar text-sidebar-foreground lg:block">
          {sidebar}
        </aside>

        {mobileOpen ? (
          <div
            className="fixed inset-0 z-40 lg:hidden"
            role="dialog"
            aria-modal="true"
            aria-label="Navigation"
          >
            <button
              type="button"
              aria-label="Close navigation"
              className="absolute inset-0 bg-black/40"
              onClick={() => setMobileOpen(false)}
            />
            <aside className="absolute inset-y-0 left-0 w-72 max-w-[85vw] border-r border-sidebar-border bg-sidebar text-sidebar-foreground shadow-lg">
              {sidebar}
            </aside>
          </div>
        ) : null}

        <div className="flex min-w-0 flex-col">
          <header className="sticky top-0 z-20 flex h-14 items-center justify-between gap-3 border-b border-border bg-background px-6 lg:px-8">
            <div className="flex items-center gap-2 lg:hidden">
              <Button
                variant="ghost"
                size="icon"
                aria-label={mobileOpen ? "Close navigation" : "Open navigation"}
                onClick={() => setMobileOpen((o) => !o)}
              >
                {mobileOpen ? <X /> : <Menu />}
              </Button>
              <Logo />
            </div>
            <div className="ml-auto flex items-center gap-1">
              <ThemeToggle />
            </div>
          </header>
          <main id="main" className="mx-auto w-full max-w-6xl flex-1 px-6 py-6 lg:px-8 lg:py-8">
            {children}
          </main>
        </div>
      </div>
    </div>
  );
}

function SidebarNav({
  items,
  onNavigate,
}: {
  items: ReturnType<typeof visibleItems>;
  onNavigate: () => void;
}) {
  const pathname = usePathname();
  const root = items[0]?.href;
  return (
    <nav aria-label="Dashboard" className="flex-1 overflow-y-auto px-3">
      <ul className="grid gap-0.5">
        {items.map((item) => {
          const active =
            item.href === root ? pathname === item.href : pathname.startsWith(item.href);
          const Icon = item.icon;
          return (
            <li key={item.href}>
              <Link
                href={item.href as Route}
                onClick={onNavigate}
                aria-current={active ? "page" : undefined}
                className={cn(
                  "flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-ui transition-colors hover:bg-sidebar-accent hover:text-sidebar-accent-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring",
                  active &&
                    "bg-sidebar-accent font-medium text-sidebar-accent-foreground [&>svg]:text-sidebar-primary",
                )}
              >
                <Icon className="size-4 shrink-0" aria-hidden />
                <span className="flex-1 truncate">{item.label}</span>
                {item.status === "planned" ? (
                  <span className="text-caption opacity-70">Soon</span>
                ) : null}
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}

function OrganizationSwitcher({
  organizations,
  activeId,
}: {
  organizations: ShellOrganization[];
  activeId?: string;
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
  return (
    <MenuRoot>
      <MenuTrigger className="flex w-full items-center gap-2 rounded-md border border-sidebar-border px-2.5 py-2 text-left text-ui hover:bg-sidebar-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring">
        <span className="flex size-6 shrink-0 items-center justify-center rounded-md bg-sidebar-accent text-caption font-medium text-sidebar-accent-foreground">
          {active?.name.charAt(0).toUpperCase()}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium">{active?.name}</span>
          <span className="block truncate text-caption opacity-70">
            {active ? roleLabel(active.role) : null}
          </span>
        </span>
        <ChevronsUpDown className="size-4 opacity-70" aria-hidden />
      </MenuTrigger>
      <MenuContent align="start">
        <MenuLabel>Organizations</MenuLabel>
        {organizations.map((o) => (
          <MenuItem key={o.id} onClick={() => select(o.id)}>
            <span className="flex-1 truncate">{o.name}</span>
            {o.id === active?.id ? <Check aria-label="Current" /> : null}
          </MenuItem>
        ))}
      </MenuContent>
    </MenuRoot>
  );
}

function UserMenu({ user }: { user: { full_name: string; email: string } }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const logout = async () => {
    await fetch("/api/auth/logout", { method: "POST" });
    queryClient.clear();
    router.replace("/auth/login");
    router.refresh();
  };
  return (
    <MenuRoot>
      <MenuTrigger className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-ui hover:bg-sidebar-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring">
        <span className="flex size-7 shrink-0 items-center justify-center rounded-full bg-sidebar-accent text-caption font-medium text-sidebar-accent-foreground">
          {user.full_name.charAt(0).toUpperCase()}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium">{user.full_name}</span>
          <span className="block truncate text-caption opacity-70">{user.email}</span>
        </span>
      </MenuTrigger>
      <MenuContent align="start">
        <MenuLabel>{user.email}</MenuLabel>
        <MenuSeparator />
        <MenuItem onClick={logout}>
          <LogOut /> Sign out
        </MenuItem>
      </MenuContent>
    </MenuRoot>
  );
}

/** Test / Live toggle. Live stays disabled until the organization is verified (enforced by the API). */
function EnvironmentIndicator({ environment }: { environment: "test" | "live" }) {
  return (
    <div
      role="group"
      aria-label="Environment"
      className="grid grid-cols-2 gap-1 rounded-md border border-sidebar-border p-0.5 text-caption"
    >
      <span
        aria-current={environment === "test" ? "true" : undefined}
        className={cn(
          "rounded-md px-2 py-1 text-center",
          environment === "test"
            ? "border border-test-border bg-test-soft text-test-soft-foreground"
            : "opacity-70",
        )}
      >
        Test
      </span>
      <span
        aria-disabled={environment !== "live"}
        title={environment === "live" ? undefined : "Live access requires a verified organization"}
        className={cn(
          "rounded-md px-2 py-1 text-center",
          environment === "live"
            ? "bg-sidebar-accent text-sidebar-accent-foreground"
            : "opacity-50",
        )}
      >
        Live
      </span>
    </div>
  );
}
