"use client";

import { ArrowLeft, ArrowRight } from "lucide-react";
import { useEffect, useRef, useSyncExternalStore } from "react";

import { Prose } from "@/components/marketing/blocks";
import { cn } from "@/lib/utils";

export interface DocSection {
  id: string;
  label: string;
  content: React.ReactNode;
}

/**
 * Documentation shown one section at a time, picked from a side menu (a row of
 * links on phones). The section follows the URL hash, so links like
 * `#webhooks` and the back button work, and each section can be shared.
 */
function subscribe(onChange: () => void) {
  window.addEventListener("hashchange", onChange);
  return () => window.removeEventListener("hashchange", onChange);
}
const readHash = () => decodeURIComponent(window.location.hash.slice(1));
const noHash = () => "";

export function DocsSections({ sections }: { sections: DocSection[] }) {
  const hash = useSyncExternalStore(subscribe, readHash, noHash);
  const active = sections.some((s) => s.id === hash) ? hash : (sections[0]?.id ?? "");
  const heading = useRef<HTMLHeadingElement>(null);

  // When a section is picked (or the page opens on one), start at its heading
  // and move focus there so keyboard and screen reader users follow along.
  useEffect(() => {
    if (!hash) return;
    heading.current?.focus({ preventScroll: true });
    heading.current?.scrollIntoView({ block: "start" });
  }, [hash]);

  const index = Math.max(
    0,
    sections.findIndex((s) => s.id === active),
  );
  const current = sections[index];
  const prev = sections[index - 1];
  const next = sections[index + 1];

  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-8 lg:grid-cols-[14rem_minmax(0,1fr)] lg:gap-12">
      <nav aria-label="Documentation" className="lg:sticky lg:top-24 lg:self-start">
        <p className="mb-2 hidden text-caption font-medium text-muted-foreground lg:block">
          On this page
        </p>
        <ul className="-mx-6 flex gap-1 overflow-x-auto px-6 pb-2 lg:mx-0 lg:grid lg:overflow-visible lg:px-0 lg:pb-0">
          {sections.map((s) => (
            <li key={s.id} className="shrink-0">
              <a
                href={`#${s.id}`}
                aria-current={s.id === current?.id ? "page" : undefined}
                className={cn(
                  "flex min-h-11 items-center rounded-md px-3 text-ui whitespace-nowrap outline-none focus-visible:ring-3 focus-visible:ring-ring lg:min-h-9",
                  s.id === current?.id
                    ? "bg-muted font-medium text-foreground"
                    : "text-muted-foreground hover:bg-muted hover:text-foreground",
                )}
              >
                {s.label}
              </a>
            </li>
          ))}
        </ul>
      </nav>
      {current ? (
        <section aria-labelledby={`${current.id}-title`} className="min-w-0 scroll-mt-24">
          <h2
            ref={heading}
            id={`${current.id}-title`}
            tabIndex={-1}
            className="text-heading outline-none"
          >
            {current.label}
          </h2>
          <Prose className="mx-0 max-w-none px-0 pb-0 lg:px-0 [&_h3]:mt-6 [&_h3]:text-subheading [&>*:first-child]:mt-3">
            {current.content}
          </Prose>
          <div className="mt-12 flex flex-wrap justify-between gap-4 border-t border-border pt-6">
            {prev ? (
              <a
                href={`#${prev.id}`}
                className="flex min-h-11 items-center gap-2 rounded-md text-ui font-medium outline-none hover:text-primary focus-visible:ring-3 focus-visible:ring-ring"
              >
                <ArrowLeft aria-hidden className="size-4" /> {prev.label}
              </a>
            ) : (
              <span />
            )}
            {next ? (
              <a
                href={`#${next.id}`}
                className="flex min-h-11 items-center gap-2 rounded-md text-ui font-medium outline-none hover:text-primary focus-visible:ring-3 focus-visible:ring-ring"
              >
                Next: {next.label} <ArrowRight aria-hidden className="size-4" />
              </a>
            ) : null}
          </div>
        </section>
      ) : null}
    </div>
  );
}
