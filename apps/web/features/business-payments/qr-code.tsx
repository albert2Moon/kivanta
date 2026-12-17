"use client";

import QRCode from "qrcode";
import { useEffect, useState } from "react";

import { Skeleton } from "@/components/ui/skeleton";

/** A QR code for `value`, drawn as dark-on-light SVG (its own light background) so phones can scan it in dark mode too. */
export function QrCode({ value, label }: { value: string; label: string }) {
  const [svg, setSvg] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    QRCode.toString(value, { type: "svg", margin: 2, errorCorrectionLevel: "M" }).then((s) => {
      if (!cancelled) setSvg(s);
    });
    return () => {
      cancelled = true;
    };
  }, [value]);
  if (!svg) return <Skeleton className="size-56" />;
  return (
    <div
      role="img"
      aria-label={label}
      className="size-56 rounded-lg border border-border bg-graphite-50 p-2 [&>svg]:size-full"
      // The SVG is generated locally from our own URL; it contains no user HTML.
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}
