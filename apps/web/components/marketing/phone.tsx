import { cn } from "@/lib/utils";

import styles from "./phone.module.css";

/** Phone widths in CSS pixels per breakpoint (mobile first). */
const SIZES = {
  sm: "[--w:180] sm:[--w:200] lg:[--w:220]",
  md: "[--w:230] sm:[--w:250] lg:[--w:270]",
  lg: "[--w:260] sm:[--w:290] lg:[--w:320]",
} as const;

export type PhoneSize = keyof typeof SIZES;

/**
 * The one phone mockup on the site: a coded flagship-style phone (no images)
 * with real HTML on its screen. The frame is decorative; `summary` tells
 * screen readers what the screen shows.
 */
export function Phone({
  children,
  summary,
  variant = "front",
  crop = "full",
  size = "md",
  finish = "graphite",
  screen = "light",
  className,
}: {
  /** The screen, designed at 390px wide. */
  children: React.ReactNode;
  /** What the screen shows, e.g. "Example receipt: UGX 45,000 received…". */
  summary: string;
  variant?: "front" | "tilted";
  crop?: "full" | "top" | "bottom";
  size?: PhoneSize;
  finish?: "graphite" | "silver";
  /** `dark` for screens with a dark background (light status bar). */
  screen?: "light" | "dark";
  className?: string;
}) {
  return (
    <figure
      className={cn(styles.root, SIZES[size], variant === "tilted" && styles.tilted, className)}
    >
      <figcaption className="sr-only">{summary}</figcaption>
      <div
        aria-hidden
        className={cn(crop === "top" && styles.cropTop, crop === "bottom" && styles.cropBottom)}
      >
        <div className={cn(styles.body, finish === "silver" && styles.silverButtons)}>
          <span className={cn(styles.button, styles.action)} />
          <span className={cn(styles.button, styles.power)} />
          <span className={cn(styles.button, styles.volUp)} />
          <span className={cn(styles.button, styles.volDown)} />
          <div className={cn(styles.phone, finish === "silver" && styles.silver)}>
            <div className={styles.bezel}>
              <div className={cn(styles.screen, screen === "dark" && styles.darkScreen)}>
                {/* Real HTML, kept out of the tab order: it's an illustration. */}
                <div className={styles.content} inert>
                  <StatusBar />
                  <div className={styles.app}>{children}</div>
                </div>
                <span className={styles.camera} />
                <span className={styles.homeIndicator} />
                <span className={styles.glare} />
              </div>
            </div>
          </div>
        </div>
      </div>
    </figure>
  );
}

function StatusBar() {
  return (
    <div className={styles.statusBar}>
      <span className="amount">13:21</span>
      <span className="flex items-center gap-1.5">
        {/* Signal */}
        <svg width="18" height="12" viewBox="0 0 18 12" fill="currentColor">
          <rect x="0" y="8" width="3" height="4" rx="1" />
          <rect x="5" y="5.5" width="3" height="6.5" rx="1" />
          <rect x="10" y="3" width="3" height="9" rx="1" />
          <rect x="15" y="0" width="3" height="12" rx="1" />
        </svg>
        {/* Network */}
        <span className="text-[13px] font-semibold">4G</span>
        {/* Battery */}
        <svg width="27" height="13" viewBox="0 0 27 13" fill="none">
          <rect
            x="0.5"
            y="0.5"
            width="23"
            height="12"
            rx="3.5"
            stroke="currentColor"
            opacity="0.4"
          />
          <rect x="2" y="2" width="17" height="9" rx="2" fill="currentColor" />
          <path
            d="M25 4.5v4c.8-.3 1.5-1.1 1.5-2s-.7-1.7-1.5-2Z"
            fill="currentColor"
            opacity="0.4"
          />
        </svg>
      </span>
    </div>
  );
}
