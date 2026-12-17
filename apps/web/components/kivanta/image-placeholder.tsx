import { ImageIcon } from "lucide-react";

import { cn } from "@/lib/utils";

/**
 * Stands in for real photography that has not been commissioned or licensed yet.
 * Never replace with AI-generated people or generic stock.
 */
export function ImagePlaceholder({
  label,
  ratio = "3/2",
  className,
}: {
  label: string;
  ratio?: "3/2" | "4/3" | "1/1" | "16/9";
  className?: string;
}) {
  return (
    <div
      role="img"
      aria-label={`Photo placeholder: ${label}`}
      style={{ aspectRatio: ratio }}
      className={cn(
        "flex w-full flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-border bg-muted p-4 text-center",
        className,
      )}
    >
      <ImageIcon className="size-5 text-muted-foreground" aria-hidden />
      <span className="text-caption text-muted-foreground">{label}</span>
    </div>
  );
}
