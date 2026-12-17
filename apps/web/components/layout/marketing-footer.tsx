import type { Route } from "next";
import Link from "next/link";

const links: { href: Route; label: string }[] = [
  { href: "/developers", label: "Developers" },
  { href: "/pricing", label: "Pricing" },
  { href: "/privacy", label: "Privacy" },
  { href: "/terms", label: "Terms" },
];

export function MarketingFooter() {
  return (
    <footer className="border-t border-border bg-background">
      <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-4 px-6 py-8 lg:px-8">
        <p className="text-ui text-muted-foreground">
          Kivanta, Kampala. Early access; payments are not live yet.
        </p>
        <nav aria-label="Footer" className="flex flex-wrap gap-6">
          {links.map((l) => (
            <Link
              key={l.href}
              href={l.href}
              className="text-ui text-muted-foreground hover:text-foreground"
            >
              {l.label}
            </Link>
          ))}
        </nav>
      </div>
    </footer>
  );
}
