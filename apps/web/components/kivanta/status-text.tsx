import { cn } from "@/lib/utils";

/**
 * Generic (non-payment) state as a dot or ring plus a sentence-case word —
 * never a filled pill. Payment states use TransactionStatusBadge instead.
 * `blocked` (suspended, rejected) is the only coloured tone.
 */
export type StatusTone = "on" | "off" | "blocked";

export function sentenceCase(value: string): string {
  const text = value.replace(/_/g, " ").trim();
  return text.charAt(0).toUpperCase() + text.slice(1).toLowerCase();
}

export function StatusText({
  tone,
  children,
  className,
}: {
  tone: StatusTone;
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-2 text-ui whitespace-nowrap",
        tone === "off" ? "text-muted-foreground" : "text-foreground",
        className,
      )}
    >
      {tone === "off" ? (
        <span
          aria-hidden
          className="size-[7px] shrink-0 rounded-full border-[1.5px] border-graphite-400"
        />
      ) : (
        <span
          aria-hidden
          className={cn(
            "size-[7px] shrink-0 rounded-full",
            tone === "blocked" ? "bg-destructive" : "bg-muted-foreground",
          )}
        />
      )}
      {children}
    </span>
  );
}

/** Maps common API states (`active`, `revoked`, `suspended` ...) to a StatusText. */
export function StateLabel({ state }: { state: string }) {
  const tone: StatusTone = ["suspended", "disabled", "rejected"].includes(state)
    ? "blocked"
    : ["active", "enabled", "verified"].includes(state)
      ? "on"
      : "off";
  return <StatusText tone={tone}>{sentenceCase(state)}</StatusText>;
}
