import * as React from "react";

import { cn } from "../cn";

/**
 * Density: `compact` (44px rows: developer workspace, Control) or `comfortable`
 * (52px rows: business dashboard). Right-align numeric columns with `numeric`.
 */
export function Table({
  className,
  density = "compact",
  ...props
}: React.TableHTMLAttributes<HTMLTableElement> & { density?: "compact" | "comfortable" }) {
  return (
    <div className="w-full overflow-x-auto">
      <table
        data-density={density}
        className={cn("group/table w-full caption-bottom text-ui", className)}
        {...props}
      />
    </div>
  );
}

export function THead(props: React.HTMLAttributes<HTMLTableSectionElement>) {
  return <thead className="border-b border-border bg-muted/50" {...props} />;
}

export function TBody(props: React.HTMLAttributes<HTMLTableSectionElement>) {
  return <tbody className="divide-y divide-border" {...props} />;
}

export function TR({ className, ...props }: React.HTMLAttributes<HTMLTableRowElement>) {
  return (
    <tr
      className={cn(
        "transition-colors hover:bg-muted/40 group-data-[density=comfortable]/table:h-13 group-data-[density=compact]/table:h-11",
        className,
      )}
      {...props}
    />
  );
}

export function TH({
  className,
  numeric,
  ...props
}: React.ThHTMLAttributes<HTMLTableCellElement> & { numeric?: boolean }) {
  return (
    <th
      scope="col"
      className={cn(
        "h-10 px-4 text-left align-middle text-caption font-medium whitespace-nowrap text-muted-foreground",
        numeric && "text-right",
        className,
      )}
      {...props}
    />
  );
}

export function TD({
  className,
  numeric,
  ...props
}: React.TdHTMLAttributes<HTMLTableCellElement> & { numeric?: boolean }) {
  return (
    <td
      className={cn("px-4 align-middle text-foreground", numeric && "amount text-right", className)}
      {...props}
    />
  );
}
