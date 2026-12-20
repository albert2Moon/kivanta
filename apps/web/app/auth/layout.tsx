import { Providers } from "@/components/providers/providers";
import Link from "next/link";

import { Logo } from "@/components/brand/logo";
import { ThemeToggle } from "@/components/layout/theme-toggle";

export default function AuthLayout({ children }: { children: React.ReactNode }) {
  return (
    <Providers>
      <div className="grid min-h-dvh lg:grid-cols-[1fr_minmax(0,34rem)]">
        <div className="flex flex-col">
          <header className="flex h-16 items-center justify-between px-6 lg:px-8">
            <Logo />
            <ThemeToggle />
          </header>
          <main id="main" className="flex flex-1 items-center justify-center px-6 py-10 lg:px-8">
            {children}
          </main>
          <footer className="px-6 py-6 text-caption text-muted-foreground lg:px-8">
            <nav aria-label="Legal" className="flex gap-4">
              <Link href="/privacy" className="hover:text-foreground">
                Privacy
              </Link>
              <Link href="/terms" className="hover:text-foreground">
                Terms
              </Link>
            </nav>
          </footer>
        </div>
        <aside className="hidden border-l border-border bg-card lg:flex lg:flex-col lg:justify-center lg:px-12">
          <p className="text-title">Every connection. Every transaction.</p>
          <ul className="mt-8 grid max-w-prose gap-4 text-body text-muted-foreground">
            <li>Organisations with role-based access for your whole team.</li>
            <li>Projects with independent sandbox and live credentials.</li>
            <li>Mobile money, email and SMS on one platform — rolling out in stages.</li>
          </ul>
        </aside>
      </div>
    </Providers>
  );
}
