"use client";

import { Button, buttonVariants, cn } from "@kivanta/ui";
import { Menu, X } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useState } from "react";

import { Logo } from "@/components/brand/logo";
import { ThemeToggle } from "@/components/layout/theme-toggle";

const links: { href: Route; label: string }[] = [
  { href: "/payments", label: "Payments" },
  { href: "/developers", label: "Developers" },
  { href: "/businesses", label: "Businesses" },
  { href: "/notifications", label: "Notifications" },
  { href: "/pricing", label: "Pricing" },
  { href: "/documentation", label: "Docs" },
];

export function MarketingHeader() {
  const pathname = usePathname();
  const [open, setOpen] = useState(false);
  return (
    <header className="sticky top-0 z-30 border-b border-border bg-background">
      <div className="mx-auto flex h-16 max-w-6xl items-center justify-between gap-6 px-6 lg:px-8">
        <Logo />
        <nav aria-label="Main" className="hidden items-center gap-1 lg:flex">
          {links.map((l) => (
            <Link
              key={l.href}
              href={l.href}
              className={cn(
                "rounded-md px-3 py-2 text-ui text-muted-foreground transition-colors hover:text-foreground",
                pathname === l.href && "text-primary",
              )}
            >
              {l.label}
            </Link>
          ))}
        </nav>
        <div className="flex items-center gap-1">
          <ThemeToggle />
          <Link
            href="/auth/login"
            className={cn(buttonVariants({ variant: "ghost" }), "hidden sm:inline-flex")}
          >
            Sign in
          </Link>
          <Link
            href="/auth/register"
            className={cn(buttonVariants({ variant: "secondary" }), "hidden sm:inline-flex")}
          >
            Create account
          </Link>
          <Button
            variant="ghost"
            size="icon"
            className="lg:hidden"
            aria-expanded={open}
            aria-controls="mobile-nav"
            aria-label={open ? "Close menu" : "Open menu"}
            onClick={() => setOpen((o) => !o)}
          >
            {open ? <X /> : <Menu />}
          </Button>
        </div>
      </div>
      {open ? (
        <nav
          id="mobile-nav"
          aria-label="Main"
          className="border-t border-border px-6 py-3 lg:hidden"
        >
          <ul className="grid gap-1">
            {links.map((l) => (
              <li key={l.href}>
                <Link
                  href={l.href}
                  onClick={() => setOpen(false)}
                  className="block rounded-md px-3 py-2 text-ui hover:bg-accent"
                >
                  {l.label}
                </Link>
              </li>
            ))}
          </ul>
          <div className="mt-3 grid grid-cols-2 gap-2">
            <Link href="/auth/login" className={buttonVariants({ variant: "outline" })}>
              Sign in
            </Link>
            <Link href="/auth/register" className={buttonVariants({ variant: "secondary" })}>
              Create account
            </Link>
          </div>
        </nav>
      ) : null}
    </header>
  );
}
