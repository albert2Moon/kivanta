"use client";

import { Menu } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useState } from "react";

import { Logo } from "@/components/brand/logo";
import { ThemeToggle } from "@/components/layout/theme-toggle";
import { Button } from "@/components/ui/button";
import {
  NavigationMenu,
  NavigationMenuItem,
  NavigationMenuLink,
  NavigationMenuList,
  navigationMenuTriggerStyle,
} from "@/components/ui/navigation-menu";
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { browserApi } from "@/lib/api/browser";
import { homePathFor } from "@/lib/home-path";

const links: { href: Route; label: string }[] = [
  { href: "/payments", label: "Payments" },
  { href: "/businesses", label: "Businesses" },
  { href: "/developers", label: "Developers" },
  { href: "/pricing", label: "Pricing" },
];

/** Where a signed-in visitor's workspace is; `null` when signed out. */
type Home = "/admin" | "/dashboard/developer" | "/dashboard/business" | "/onboarding" | null;

function homeLabel(home: Exclude<Home, null>) {
  if (home === "/admin") return "Open Control";
  if (home === "/onboarding") return "Continue setup";
  return "Open dashboard";
}

/** Signed-in visitors get a way back to their workspace; checked in the browser so pages stay static. */
function useHome(): Home {
  const [home, setHome] = useState<Home>(null);
  useEffect(() => {
    let live = true;
    browserApi
      .GET("/v1/me")
      .then(({ data }) => {
        if (live && data) setHome(homePathFor(data.data));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  return home;
}

export function MarketingHeader() {
  const pathname = usePathname();
  const home = useHome();
  const [open, setOpen] = useState(false);
  return (
    <header className="sticky top-0 z-30 border-b border-border bg-background">
      <div className="mx-auto flex h-16 max-w-6xl items-center justify-between gap-6 px-6 lg:px-8">
        <div className="flex items-center gap-8">
          <Logo />
          <NavigationMenu className="hidden lg:flex">
            <NavigationMenuList>
              {links.map((l) => (
                <NavigationMenuItem key={l.href}>
                  <NavigationMenuLink
                    render={<Link href={l.href} />}
                    active={pathname === l.href}
                    className={navigationMenuTriggerStyle()}
                  >
                    {l.label}
                  </NavigationMenuLink>
                </NavigationMenuItem>
              ))}
            </NavigationMenuList>
          </NavigationMenu>
        </div>
        <div className="flex items-center gap-1">
          <ThemeToggle className="size-11" />
          {home ? (
            <Button
              className="hidden h-11 px-4 sm:inline-flex"
              render={<Link href={home} />}
              nativeButton={false}
            >
              {homeLabel(home)}
            </Button>
          ) : (
            <>
              <Button
                variant="ghost"
                className="hidden h-11 px-4 sm:inline-flex"
                render={<Link href="/auth/login" />}
                nativeButton={false}
              >
                Sign in
              </Button>
              <Button
                // The home page hero has the primary "Get early access"; one primary per view.
                variant={pathname === "/" ? "outline" : "default"}
                className="hidden h-11 px-4 sm:inline-flex"
                render={<Link href="/auth/register" />}
                nativeButton={false}
              >
                Get early access
              </Button>
            </>
          )}
          <Sheet open={open} onOpenChange={setOpen}>
            <SheetTrigger
              render={
                <Button
                  variant="ghost"
                  size="icon"
                  className="size-11 lg:hidden"
                  aria-label="Open menu"
                />
              }
            >
              <Menu />
            </SheetTrigger>
            <SheetContent side="right" className="w-72">
              <SheetHeader>
                <SheetTitle>Menu</SheetTitle>
              </SheetHeader>
              <nav aria-label="Main" className="grid gap-1 px-4">
                {links.map((l) => (
                  <Link
                    key={l.href}
                    href={l.href}
                    onClick={() => setOpen(false)}
                    className="flex min-h-11 items-center rounded-md px-3 text-ui outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring"
                  >
                    {l.label}
                  </Link>
                ))}
              </nav>
              <div className="mt-4 grid gap-2 px-4">
                {home ? (
                  <Button className="h-11" render={<Link href={home} />} nativeButton={false}>
                    {homeLabel(home)}
                  </Button>
                ) : (
                  <>
                    <Button
                      variant="outline"
                      className="h-11"
                      render={<Link href="/auth/login" />}
                      nativeButton={false}
                    >
                      Sign in
                    </Button>
                    <Button
                      className="h-11"
                      render={<Link href="/auth/register" />}
                      nativeButton={false}
                    >
                      Get early access
                    </Button>
                  </>
                )}
              </div>
            </SheetContent>
          </Sheet>
        </div>
      </div>
    </header>
  );
}
