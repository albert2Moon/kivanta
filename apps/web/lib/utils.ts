import { clsx, type ClassValue } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

/**
 * tailwind-merge must know the design system's custom type scale. Without this
 * it treats `text-ui`, `text-caption` … as text colours and silently drops real
 * colour classes such as `text-primary-foreground` when both appear.
 */
const twMerge = extendTailwindMerge({
  extend: {
    classGroups: {
      "font-size": [{ text: ["display", "title", "heading", "body", "ui", "caption", "code"] }],
    },
  },
});

/** Merges class names, resolving conflicting Tailwind utilities (shadcn convention). */
export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}
