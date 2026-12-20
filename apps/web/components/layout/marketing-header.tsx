"use client";

import { Menu, X } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useState } from "react";

import { Logo } from "@/components/brand/logo";
import { ThemeToggle } from "@/components/layout/theme-toggle";
import { Button } from "@/components/ui/button";
import { browserApi } from "@/lib/api/browser";
import { homePathFor } from "@/lib/home-path";
import { cn } from "@/lib/utils";

const links: { href: Route; label: string }[] = [
  { href: "/payments", label: "Payments" },
  { href: "/notifications", label: "SMS and email" },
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

const navLink =
  "inline-flex min-h-11 items-center rounded-md px-3 text-ui font-medium outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring";

export function MarketingHeader() {
  const pathname = usePathname();
  const home = useHome();
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  const cta = home ? (
    <Button className="h-11 px-4" render={<Link href={home} />} nativeButton={false}>
      {homeLabel(home)}
    </Button>
  ) : (
    <Button
      // The home page hero has the primary "Get early access"; one primary per view.
      variant={pathname === "/" ? "outline" : "default"}
      className="h-11 px-4"
      render={<Link href="/auth/register" />}
      nativeButton={false}
    >
      Get early access
    </Button>
  );

  return (
    <header className="sticky top-0 z-30 border-b border-border bg-background">
      <div className="mx-auto flex h-16 max-w-6xl items-center justify-between gap-4 px-6 lg:px-8">
        <div className="flex items-center gap-6">
          <Logo />
          <nav aria-label="Main" className="hidden lg:block">
            <ul className="flex items-center gap-1">
              {links.map((l) => (
                <li key={l.href}>
                  <Link
                    href={l.href}
                    aria-current={pathname === l.href ? "page" : undefined}
                    className={cn(navLink, pathname === l.href && "text-primary")}
                  >
                    {l.label}
                  </Link>
                </li>
              ))}
            </ul>
          </nav>
        </div>
        <div className="flex items-center gap-1">
          <ThemeToggle className="hidden size-11 lg:inline-flex" />
          {home ? null : (
            <Link href="/auth/login" className={cn(navLink, "hidden lg:inline-flex")}>
              Sign in
            </Link>
          )}
          {cta}
          <Button
            variant="ghost"
            size="icon"
            className="size-11 lg:hidden"
            aria-label={open ? "Close menu" : "Open menu"}
            aria-expanded={open}
            aria-controls="mobile-menu"
            onClick={() => setOpen((o) => !o)}
          >
            {open ? <X /> : <Menu />}
          </Button>
        </div>
      </div>
      {open ? (
        <nav
          id="mobile-menu"
          aria-label="Main"
          className="border-t border-border bg-background px-6 pt-2 pb-4 lg:hidden"
        >
          <ul className="grid">
            {links.map((l) => (
              <li key={l.href}>
                <Link
                  href={l.href}
                  onClick={() => setOpen(false)}
                  aria-current={pathname === l.href ? "page" : undefined}
                  className={cn(navLink, "w-full text-body")}
                >
                  {l.label}
                </Link>
              </li>
            ))}
            {home ? null : (
              <li>
                <Link
                  href="/auth/login"
                  onClick={() => setOpen(false)}
                  className={cn(navLink, "w-full text-body")}
                >
                  Sign in
                </Link>
              </li>
            )}
          </ul>
          <div className="mt-2 flex items-center justify-between border-t border-border pt-2">
            <span className="px-3 text-ui text-muted-foreground">Theme</span>
            <ThemeToggle className="size-11" />
          </div>
        </nav>
      ) : null}
    </header>
  );
}
