import { cn } from "@/lib/utils";

export interface KpiItem {
  label: string;
  value: React.ReactNode;
  footnote?: React.ReactNode;
}

/**
 * KPI figures in one bordered panel separated by vertical dividers (design
 * system: not one card per figure). Only render figures that exist; when there
 * is no data yet, use `KpiPending` instead of rows of dashes.
 */
export function KpiRow({ items, className }: { items: KpiItem[]; className?: string }) {
  const cols: Record<number, string> = {
    1: "",
    2: "sm:grid-cols-2",
    3: "sm:grid-cols-3",
    4: "sm:grid-cols-2 lg:grid-cols-4",
  };
  return (
    <dl
      className={cn(
        "grid rounded-xl border border-border bg-card",
        cols[items.length] ?? "sm:grid-cols-3",
        className,
      )}
    >
      {items.map((item, i) => (
        <div
          key={item.label}
          className={cn("px-5 py-4", i > 0 && "border-t border-border sm:border-t-0 sm:border-l")}
        >
          <dt className="text-caption text-muted-foreground">{item.label}</dt>
          <dd className="amount mt-1 text-display">{item.value}</dd>
          {item.footnote ? (
            <div className="mt-1 text-caption text-muted-foreground">{item.footnote}</div>
          ) : null}
        </div>
      ))}
    </dl>
  );
}

/** One muted line standing in for a KPI row whose data does not exist yet. */
export function KpiPending({ children }: { children: React.ReactNode }) {
  return (
    <p className="rounded-xl border border-dashed border-border px-5 py-3 text-ui text-muted-foreground">
      {children}
    </p>
  );
}
