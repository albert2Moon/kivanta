/**
 * Product illustrations for the marketing site, built from real components so
 * they stay crisp and on-brand. Sample names, numbers and amounts are
 * illustrative. Network tiles show the network name on a neutral tile: official
 * MTN and Airtel logos may only be added with each brand's permission.
 */
import { Check, Copy, Link2, MessageSquare, Smartphone } from "lucide-react";

import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import { cn } from "@/lib/utils";

export function NetworkTile({ name, selected }: { name: "MTN" | "Airtel"; selected?: boolean }) {
  return (
    <span
      className={cn(
        "inline-flex h-5 min-w-9 items-center justify-center rounded-sm border border-border bg-muted px-1 text-caption font-medium text-foreground",
        selected && "border-foreground",
      )}
    >
      {name}
    </span>
  );
}

/** A simple phone frame. Kept to the design system's radius scale. */
export function PhoneFrame({
  children,
  className,
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn("w-[280px] rounded-2xl border border-border bg-card p-2 shadow-lg", className)}
    >
      <div className="mx-auto mb-2 h-1.5 w-16 rounded-full bg-muted" aria-hidden />
      <div className="overflow-hidden rounded-xl border border-border bg-background">
        {children}
      </div>
    </div>
  );
}

/** Hosted checkout as a customer sees it. */
export function CheckoutScreen() {
  return (
    <div className="grid gap-4 p-4">
      <div>
        <p className="text-caption text-muted-foreground">Pay to</p>
        <p className="text-ui font-medium">Mama Nalongo&apos;s Shop</p>
      </div>
      <Amount value={45000} size="display" />
      <div className="grid gap-1.5">
        <span className="text-caption text-muted-foreground">Your mobile money number</span>
        <div className="flex h-9 items-center justify-between rounded-md border border-input bg-card px-3">
          <span className="amount text-ui">+256 772 418 093</span>
          <NetworkTile name="MTN" selected />
        </div>
      </div>
      <div className="flex h-10 items-center justify-center rounded-md bg-primary text-ui font-medium text-primary-foreground">
        Pay UGX 45,000
      </div>
      <p className="text-center text-caption text-muted-foreground">
        You&apos;ll approve the payment on your phone.
      </p>
    </div>
  );
}

/** The SMS a merchant receives when a payment arrives. */
export function MerchantSmsCard({ className }: { className?: string }) {
  return (
    <div
      className={cn(
        "w-[260px] rounded-lg border border-border bg-popover p-3 shadow-md",
        className,
      )}
    >
      <div className="flex items-center gap-2 text-caption text-muted-foreground">
        <MessageSquare className="size-3.5" aria-hidden /> SMS from Kivanta
      </div>
      <p className="mt-1.5 text-ui">
        You received UGX 45,000 from 0772 418 093 for Mama Nalongo&apos;s Shop.
      </p>
    </div>
  );
}

export function HeroVisual() {
  return (
    <div
      className="relative mx-auto w-fit pb-20 pl-6 sm:pl-10"
      role="img"
      aria-label="Illustration: a customer paying UGX 45,000 by MTN mobile money, and the SMS the shop receives"
    >
      <PhoneFrame>
        <CheckoutScreen />
      </PhoneFrame>
      <MerchantSmsCard className="absolute bottom-0 -left-2 sm:-left-8" />
    </div>
  );
}

/* --------------------------------------------------------------------------
 * Small fragments for "How it works" and feature cards
 * ------------------------------------------------------------------------ */

function Fragment({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <div aria-hidden className={cn("rounded-lg border border-border bg-background p-3", className)}>
      {children}
    </div>
  );
}

export function PaymentLinkFragment() {
  return (
    <Fragment>
      <p className="text-caption text-muted-foreground">Payment link</p>
      <div className="mt-1 flex items-center justify-between gap-2">
        <span className="flex min-w-0 items-center gap-1.5 text-ui">
          <Link2 className="size-3.5 shrink-0 text-muted-foreground" />
          <span className="truncate">pay.kivanta.example/nalongo</span>
        </span>
        <Copy className="size-3.5 shrink-0 text-muted-foreground" />
      </div>
      <div className="mt-2">
        <Amount value={45000} />
      </div>
    </Fragment>
  );
}

export function ApproveFragment() {
  return (
    <Fragment>
      <div className="flex items-center gap-2 text-ui font-medium">
        <Smartphone className="size-4 text-muted-foreground" /> Approve on your phone
      </div>
      <p className="mt-1 text-caption text-muted-foreground">
        Enter your PIN to pay UGX 45,000 to Mama Nalongo&apos;s Shop.
      </p>
      <div className="mt-2 flex gap-1.5">
        <NetworkTile name="MTN" selected />
        <NetworkTile name="Airtel" />
      </div>
    </Fragment>
  );
}

const payments = [
  { who: "+256 772 418 093", amount: 45000, status: "successful" as const },
  { who: "+256 701 220 415", amount: 12500, status: "pending" as const },
  { who: "+256 782 330 118", amount: 250000, status: "successful" as const },
];

export function PaymentsListFragment({ rows = 2 }: { rows?: number }) {
  return (
    <Fragment className="grid gap-2">
      {payments.slice(0, rows).map((p) => (
        <div key={p.who} className="flex items-center justify-between gap-3">
          <div className="grid">
            <span className="amount text-ui">{p.who}</span>
            <TransactionStatusBadge status={p.status} className="text-caption" />
          </div>
          <Amount value={p.amount} />
        </div>
      ))}
    </Fragment>
  );
}

export function QrFragment() {
  // Decorative pattern only: not a scannable code.
  const cells = ["1110111", "1010101", "1110111", "0001000", "1101011", "0110110", "1011101"];
  return (
    <Fragment className="flex items-center gap-4">
      <div className="grid grid-cols-7 gap-0.5" aria-hidden>
        {cells
          .join("")
          .split("")
          .map((c, i) => (
            <span
              key={i}
              className={cn("size-2.5 rounded-sm", c === "1" ? "bg-foreground" : "bg-muted")}
            />
          ))}
      </div>
      <div>
        <p className="text-ui font-medium">Scan to pay</p>
        <p className="text-caption text-muted-foreground">Counter 1, Kikuubo</p>
      </div>
    </Fragment>
  );
}

export function InvoiceFragment() {
  return (
    <Fragment className="grid gap-1.5">
      <div className="flex justify-between text-caption text-muted-foreground">
        <span>Invoice INV-0042</span>
        <span>Due 30 Jan</span>
      </div>
      <div className="flex justify-between text-ui">
        <span>School fees, Term 1</span>
        <Amount value={850000} />
      </div>
      <div className="mt-1 flex h-7 items-center justify-center rounded-md border border-border text-caption font-medium">
        Pay with mobile money
      </div>
    </Fragment>
  );
}

export function SmsFragment() {
  return (
    <Fragment>
      <p className="text-caption text-muted-foreground">SMS to your customer</p>
      <p className="mt-1 text-ui">
        Thank you. Mama Nalongo&apos;s Shop received your payment of UGX 45,000.
      </p>
    </Fragment>
  );
}

export function ReportFragment() {
  const bars = [40, 65, 30, 80, 55, 90, 70];
  return (
    <Fragment>
      <div className="flex items-baseline justify-between">
        <span className="text-caption text-muted-foreground">This week</span>
        <Amount value={1250000} compact />
      </div>
      <div className="mt-2 flex h-12 items-end gap-1">
        {bars.map((h, i) => (
          <span key={i} className="flex-1 rounded-sm bg-chart-1" style={{ height: `${h}%` }} />
        ))}
      </div>
    </Fragment>
  );
}

export function DoneFragment() {
  return (
    <Fragment className="flex items-center gap-2">
      <Check className="size-4 text-success" />
      <span className="text-ui">Payment received</span>
      <span className="ml-auto">
        <Amount value={45000} />
      </span>
    </Fragment>
  );
}
