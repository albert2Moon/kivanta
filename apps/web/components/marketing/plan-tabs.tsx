"use client";

import { Children, useState } from "react";

import { cn } from "@/lib/utils";

/**
 * Phones show one plan at a time behind tabs; wider screens show every plan side by side.
 * Each child is one plan column (an `li`), rendered on the server.
 */
export function PlanTabs({ names, children }: { names: string[]; children: React.ReactNode }) {
  const [active, setActive] = useState(0);
  const columns = Children.toArray(children);
  return (
    <>
      <div
        role="tablist"
        aria-label="Plans"
        className="mb-6 flex gap-1 rounded-lg bg-muted p-1 md:hidden"
      >
        {names.map((name, i) => (
          <button
            key={name}
            type="button"
            role="tab"
            id={`plan-tab-${i}`}
            aria-selected={active === i}
            aria-controls={`plan-panel-${i}`}
            onClick={() => setActive(i)}
            className={cn(
              "min-h-11 flex-1 rounded-md text-ui font-medium outline-none focus-visible:ring-3 focus-visible:ring-ring",
              active === i ? "bg-background text-foreground" : "text-muted-foreground",
            )}
          >
            {name}
          </button>
        ))}
      </div>
      <ul className="grid gap-x-10 gap-y-10 md:grid-cols-3">
        {columns.map((column, i) => (
          <li
            key={names[i] ?? i}
            id={`plan-panel-${i}`}
            aria-labelledby={`plan-tab-${i}`}
            className={cn("flex-col md:flex", active === i ? "flex" : "hidden")}
          >
            {column}
          </li>
        ))}
      </ul>
    </>
  );
}
