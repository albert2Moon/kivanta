import { MarketingFooter } from "@/components/layout/marketing-footer";
import { MarketingHeader } from "@/components/layout/marketing-header";

/**
 * Static: nothing here reads cookies, so marketing pages are prerendered and
 * cached. The header finds out in the browser whether the visitor is signed in.
 */
export default function MarketingLayout({ children }: { children: React.ReactNode }) {
  return (
    <div className="flex min-h-dvh flex-col">
      <a
        href="#main"
        className="sr-only focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50 focus:rounded-md focus:bg-card focus:px-3 focus:py-2"
      >
        Skip to content
      </a>
      <p className="border-b border-border bg-card px-6 py-2 text-center text-caption text-muted-foreground">
        Early access: payments open once MTN and Airtel certification is complete.
      </p>
      <MarketingHeader />
      <main id="main" className="flex-1">
        {children}
      </main>
      <MarketingFooter />
    </div>
  );
}
