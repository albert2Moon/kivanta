// components/kivanta/transaction-status-badge.tsx
// Dot plus word, no filled pill. Only money that moved gets colour:
// successful is green, failed is red, everything else stays graphite.
import { Clock, Loader2, RotateCcw, type LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";

export type TransactionStatus =
  | "created"
  | "pending"
  | "processing"
  | "successful"
  | "failed"
  | "cancelled"
  | "expired"
  | "reversed";

type Marker =
  | { kind: "dot"; className: string }
  | { kind: "ring" }
  | { kind: "icon"; icon: LucideIcon; spin?: boolean };

const STATUS: Record<TransactionStatus, { label: string; marker: Marker; quiet?: boolean }> = {
  successful: { label: "Successful", marker: { kind: "dot", className: "bg-success" } },
  failed: { label: "Failed", marker: { kind: "dot", className: "bg-destructive" } },
  pending: { label: "Pending", marker: { kind: "icon", icon: Clock } },
  processing: { label: "Processing", marker: { kind: "icon", icon: Loader2, spin: true } },
  reversed: { label: "Reversed", marker: { kind: "icon", icon: RotateCcw }, quiet: true },
  created: { label: "Created", marker: { kind: "ring" }, quiet: true },
  cancelled: { label: "Cancelled", marker: { kind: "ring" }, quiet: true },
  expired: { label: "Expired", marker: { kind: "ring" }, quiet: true },
};

function StatusMarker({ marker }: { marker: Marker }) {
  if (marker.kind === "dot")
    return (
      <span aria-hidden className={cn("size-[7px] shrink-0 rounded-full", marker.className)} />
    );
  if (marker.kind === "ring")
    return (
      <span
        aria-hidden
        className="size-[7px] shrink-0 rounded-full border-[1.5px] border-graphite-400"
      />
    );
  const Icon = marker.icon;
  return (
    <Icon
      aria-hidden
      strokeWidth={2.25}
      className={cn(
        "size-3.5 shrink-0 text-muted-foreground",
        marker.spin && "animate-spin [animation-duration:1.6s] motion-reduce:animate-none",
      )}
    />
  );
}

export function TransactionStatusBadge({
  status,
  className,
}: {
  status: TransactionStatus;
  className?: string;
}) {
  const { label, marker, quiet } = STATUS[status];
  return (
    <span
      className={cn(
        "inline-flex items-center gap-2 text-ui whitespace-nowrap",
        quiet ? "text-muted-foreground" : "text-foreground",
        className,
      )}
    >
      <StatusMarker marker={marker} />
      {label}
    </span>
  );
}

// ---------------------------------------------------------------------------
// Money
// UGX has no minor unit, so no decimals. The currency code is kept separate
// from the figure so other currencies can be added later.

export function formatAmount(amount: number, { compact = false } = {}) {
  return new Intl.NumberFormat("en-UG", {
    maximumFractionDigits: compact ? 2 : 0,
    notation: compact ? "compact" : "standard",
  }).format(amount); // 1,250,000 or 1.25M
}

type AmountProps = {
  value: number;
  currency?: string;
  size?: "ui" | "heading" | "display";
  compact?: boolean;
  reversed?: boolean;
  className?: string;
};

const SIZE = {
  ui: { figure: "text-ui font-medium", code: "text-caption" },
  heading: { figure: "text-heading", code: "text-caption" },
  display: { figure: "text-display", code: "text-ui font-normal tracking-normal" },
};

/** "UGX" small and grey, figure in tabular numerals. Reversed amounts are struck through. */
export function Amount({
  value,
  currency = "UGX",
  size = "ui",
  compact,
  reversed,
  className,
}: AmountProps) {
  const s = SIZE[size];
  return (
    <span
      className={cn(
        "amount inline-flex items-baseline gap-1.5 whitespace-nowrap",
        reversed && "text-muted-foreground line-through decoration-graphite-400",
        className,
      )}
    >
      <span className={cn(s.code, "text-muted-foreground")}>{currency}</span>
      <span className={s.figure}>{formatAmount(value, { compact })}</span>
    </span>
  );
}
