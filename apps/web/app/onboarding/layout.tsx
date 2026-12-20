import { Providers } from "@/components/providers/providers";
import { redirect } from "next/navigation";

import { Logo } from "@/components/brand/logo";
import { ThemeToggle } from "@/components/layout/theme-toggle";
import { getSession } from "@/lib/api/server";

export default async function OnboardingLayout({ children }: { children: React.ReactNode }) {
  const session = await getSession();
  if (!session) redirect("/auth/login?next=/onboarding");
  return (
    <Providers>
      <div className="min-h-dvh">
        <header className="border-b border-border">
          <div className="mx-auto flex h-14 max-w-3xl items-center justify-between px-4 sm:px-6">
            <Logo />
            <div className="flex items-center gap-3">
              <span className="hidden text-caption text-muted-foreground sm:inline">
                {session.user.email}
              </span>
              <ThemeToggle />
            </div>
          </div>
        </header>
        <main id="main" className="mx-auto max-w-3xl px-4 py-8 sm:px-6 sm:py-12">
          {children}
        </main>
      </div>
    </Providers>
  );
}
