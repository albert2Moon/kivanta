"use client";

import { TestBand } from "@/components/kivanta/test-mode";
import { AppSidebar, type AppSidebarProps } from "@/components/layout/app-sidebar";
import { SiteHeader } from "@/components/layout/site-header";
import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar";
import { cn } from "@/lib/utils";

/**
 * dashboard-01 layout adapted to Kivanta: SidebarProvider + SidebarInset, a
 * site header, and content left-aligned to the sidebar (max 1400px, no centring).
 * Control (admin) adds `theme-control` for its graphite sidebar.
 */
export function DashboardShell({
  breadcrumbRoot,
  headerAside,
  children,
  ...sidebar
}: AppSidebarProps & {
  breadcrumbRoot: string;
  /** Right side of the site header (e.g. "API reference", "Updated 13:24 EAT"). */
  headerAside?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <>
      {sidebar.environment === "test" ? (
        <div className="fixed inset-x-0 top-0 z-50">
          <TestBand />
        </div>
      ) : null}
      <SidebarProvider className={cn(sidebar.section === "admin" && "theme-control")}>
        <AppSidebar {...sidebar} />
        <SidebarInset>
          <SiteHeader section={sidebar.section} context={breadcrumbRoot} aside={headerAside} />
          <main id="main" className="w-full max-w-[1400px] flex-1 px-6 py-6 lg:px-8 lg:py-8">
            {children}
          </main>
        </SidebarInset>
      </SidebarProvider>
    </>
  );
}
