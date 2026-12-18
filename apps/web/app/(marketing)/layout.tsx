import { MarketingFooter } from "@/components/layout/marketing-footer";
import { MarketingHeader } from "@/components/layout/marketing-header";
import { getOptionalSession, homePathFor } from "@/lib/api/server";

export default async function MarketingLayout({ children }: { children: React.ReactNode }) {
  // Signed-in visitors get a way back to their workspace instead of the sign-in form.
  const session = await getOptionalSession();
  const home = session ? homePathFor(session) : null;
  return (
    <div className="flex min-h-dvh flex-col">
      <a
        href="#main"
        className="sr-only focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50 focus:rounded-md focus:bg-card focus:px-3 focus:py-2"
      >
        Skip to content
      </a>
      <MarketingHeader home={home} />
      <main id="main" className="flex-1">
        {children}
      </main>
      <MarketingFooter />
    </div>
  );
}
