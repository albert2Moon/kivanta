import type { Route } from "next";
import Link from "next/link";

import { Logo } from "@/components/brand/logo";

const columns: { title: string; links: { href: Route; label: string }[] }[] = [
  {
    title: "Product",
    links: [
      { href: "/payments", label: "Payments" },
      { href: "/businesses", label: "Businesses" },
      { href: "/notifications", label: "SMS and email" },
      { href: "/pricing", label: "Pricing" },
    ],
  },
  {
    title: "Build",
    links: [
      { href: "/developers", label: "Developers" },
      { href: "/documentation", label: "Documentation" },
    ],
  },
  {
    title: "Company",
    links: [
      { href: "/about", label: "About" },
      { href: "/contact", label: "Contact" },
      { href: "/privacy", label: "Privacy" },
      { href: "/terms", label: "Terms" },
    ],
  },
];

export function MarketingFooter() {
  return (
    <footer className="border-t border-border bg-card">
      <div className="mx-auto grid max-w-6xl gap-10 px-6 py-12 lg:px-8 md:grid-cols-[1.5fr_repeat(3,1fr)]">
        <div>
          <Logo />
          <p className="mt-3 max-w-xs text-ui text-muted-foreground">
            Get paid by mobile money and keep customers updated. Every connection. Every
            transaction.
          </p>
        </div>
        {columns.map((col) => (
          <div key={col.title}>
            <h2 className="text-caption font-medium text-muted-foreground">{col.title}</h2>
            <ul className="mt-3 grid gap-2">
              {col.links.map((l) => (
                <li key={l.href}>
                  <Link href={l.href} className="text-ui text-foreground/80 hover:text-foreground">
                    {l.label}
                  </Link>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
      <div className="border-t border-border">
        <p className="mx-auto max-w-6xl px-6 py-5 text-caption text-muted-foreground lg:px-8">
          © {new Date().getUTCFullYear()} Kivanta (working name). Early access. Payments are not
          live yet.
        </p>
      </div>
    </footer>
  );
}
