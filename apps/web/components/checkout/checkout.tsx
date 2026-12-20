/**
 * Hosted checkout screens (design system §6: single column, max 420px, mobile
 * first, one considered motion on success). Presentational and props-driven:
 * they are wired to the payment engine once collections exist. Until then they
 * appear on /design and in marketing illustrations only.
 */
import { Check, CircleCheck, Clock, ShieldCheck, Smartphone, X } from "lucide-react";

import { Amount } from "@/components/kivanta/transaction-status-badge";
import { Button } from "@/components/ui/button";
import { networkLogos } from "@/lib/site";
import { cn } from "@/lib/utils";
import type { Network } from "@/lib/phone";

export const networkName: Record<Network, string> = {
  mtn: "MTN Mobile Money",
  airtel: "Airtel Money",
};
const networkShort: Record<Network, string> = { mtn: "MTN MoMo", airtel: "Airtel Money" };

/**
 * The network in a small tile: the official logo when its file is installed
 * (square, full-bleed, shown as supplied and never recoloured), otherwise the
 * plain name.
 * Decorative: the network's name is always written next to it.
 */
export function ProviderTile({ network, className }: { network: Network; className?: string }) {
  const logo = networkLogos[network];
  return (
    <span
      aria-hidden
      className={cn(
        "inline-flex size-12 shrink-0 items-center justify-center overflow-hidden rounded-md text-caption font-medium leading-none",
        logo ? null : "border border-border bg-muted",
        className,
      )}
    >
      {logo ? (
        // eslint-disable-next-line @next/next/no-img-element -- tiny static brand asset
        <img src={logo} alt="" className="size-full object-cover" />
      ) : network === "mtn" ? (
        "MTN"
      ) : (
        "Airtel"
      )}
    </span>
  );
}

export interface CheckoutMerchant {
  name: string;
  location?: string;
  verified: boolean;
}

function initials(name: string) {
  return name
    .split(/\s+/)
    .map((p) => p.charAt(0))
    .slice(0, 2)
    .join("")
    .toUpperCase();
}

function Shell({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <div
      className={cn(
        "mx-auto flex min-h-full w-full max-w-[420px] flex-col bg-background",
        className,
      )}
    >
      {children}
    </div>
  );
}

function MiniHeader({ merchant, amount }: { merchant: CheckoutMerchant; amount: number }) {
  return (
    <div className="flex items-center justify-between gap-3 border-b border-border bg-card px-6 py-4">
      <span className="truncate text-ui font-medium">{merchant.name}</span>
      <Amount value={amount} />
    </div>
  );
}

function Footer({ children }: { children: React.ReactNode }) {
  return <div className="mt-auto grid gap-3 px-6 pt-8 pb-8">{children}</div>;
}

/* ---------------------------------------------------------------- 1. Pay */

export function CheckoutPay({
  merchant,
  amount,
  description,
  phone,
  network,
}: {
  merchant: CheckoutMerchant;
  amount: number;
  description: string;
  phone: string;
  network: Network | null;
}) {
  return (
    <Shell>
      <div className="grid gap-6 border-b border-border bg-card px-6 pt-6 pb-6">
        <div className="flex items-center gap-3">
          <span className="flex size-11 shrink-0 items-center justify-center rounded-full bg-muted text-ui font-medium">
            {initials(merchant.name)}
          </span>
          <div className="min-w-0">
            <p className="truncate text-body font-medium">{merchant.name}</p>
            <p className="flex flex-wrap items-center gap-1.5 text-caption text-muted-foreground">
              {merchant.location ? <span>{merchant.location}</span> : null}
              {merchant.location && merchant.verified ? <span aria-hidden>·</span> : null}
              {merchant.verified ? (
                <span className="inline-flex items-center gap-1 text-primary">
                  <ShieldCheck className="size-3.5" aria-hidden /> Verified business
                </span>
              ) : null}
            </p>
          </div>
        </div>
        <div>
          <p className="text-ui text-muted-foreground">You&apos;re paying</p>
          <Amount value={amount} size="display" className="mt-1" />
          <p className="mt-1 text-ui text-muted-foreground">{description}</p>
        </div>
      </div>
      <div className="grid gap-4 px-6 pt-6">
        <div className="grid gap-2">
          <span className="text-ui font-medium">Mobile money number</span>
          <div className="flex h-11 items-center overflow-hidden rounded-md border border-primary bg-card ring-3 ring-ring/20">
            <span className="flex h-full items-center border-r border-border px-3 text-body text-muted-foreground">
              +256
            </span>
            <span className="amount px-3 text-body">{phone}</span>
          </div>
        </div>
        {network ? (
          <div className="flex items-center gap-3 rounded-lg border border-border bg-card p-3">
            <ProviderTile network={network} />
            <div className="min-w-0 flex-1">
              <p className="text-ui font-medium">{networkName[network]}</p>
              <p className="text-caption text-muted-foreground">Detected from your number</p>
            </div>
            <span className="text-ui font-medium text-primary">Change</span>
          </div>
        ) : null}
        <p className="text-ui text-muted-foreground">
          You&apos;ll get a prompt on this phone to approve the payment with your PIN. Kivanta never
          asks for your PIN.
        </p>
      </div>
      <Footer>
        <Button size="lg" className="h-12 w-full text-body">
          Pay UGX {amount.toLocaleString("en-UG")}
        </Button>
        <p className="text-center text-caption text-muted-foreground">Secured by Kivanta</p>
      </Footer>
    </Shell>
  );
}

/* ---------------------------------------------------------------- 2. Waiting */

export function CheckoutWaiting({
  merchant,
  amount,
  phone,
  network,
  expiresIn,
}: {
  merchant: CheckoutMerchant;
  amount: number;
  phone: string;
  network: Network;
  /** e.g. "2:41" */
  expiresIn: string;
}) {
  const steps = [
    { label: `Request sent to ${network === "mtn" ? "MTN" : "Airtel"}`, state: "done" as const },
    { label: "Waiting for your PIN", state: "current" as const },
    { label: "Payment confirmed", state: "todo" as const },
  ];
  return (
    <Shell>
      <MiniHeader merchant={merchant} amount={amount} />
      <div className="grid justify-items-center gap-4 px-6 pt-10 text-center">
        <div className="relative size-24" role="status" aria-label="Waiting for approval">
          <svg viewBox="0 0 100 100" className="absolute inset-0 size-full" aria-hidden>
            <circle cx="50" cy="50" r="46" fill="none" strokeWidth="4" className="stroke-border" />
            <circle
              cx="50"
              cy="50"
              r="46"
              fill="none"
              strokeWidth="4"
              strokeLinecap="round"
              strokeDasharray="72 289"
              className="origin-center animate-spin stroke-primary [animation-duration:2.4s] motion-reduce:animate-none"
            />
          </svg>
          <Smartphone className="absolute inset-0 m-auto size-8" aria-hidden />
        </div>
        <h1 className="text-title">Approve on your phone</h1>
        <p className="text-body text-muted-foreground">
          We sent a request to <span className="amount text-foreground">{phone}</span>. Enter your{" "}
          {networkShort[network]} PIN to pay UGX {amount.toLocaleString("en-UG")}.
        </p>
      </div>
      <div className="px-6 pt-6">
        <ol className="rounded-xl border border-border bg-card px-5">
          {steps.map((s, i) => (
            <li
              key={s.label}
              className={cn("flex items-center gap-3 py-4", i > 0 && "border-t border-border")}
            >
              {s.state === "done" ? (
                <CircleCheck className="size-5 text-success" aria-label="Done" />
              ) : s.state === "current" ? (
                <Clock className="size-5 text-primary" aria-label="In progress" />
              ) : (
                <span
                  aria-label="Not yet"
                  className="size-5 rounded-full border-[1.5px] border-graphite-400"
                />
              )}
              <span className={cn("text-body", s.state !== "current" && "text-muted-foreground")}>
                {s.label}
              </span>
            </li>
          ))}
        </ol>
        <p className="amount mt-4 text-center text-ui text-muted-foreground">
          The request expires in {expiresIn}.
        </p>
      </div>
      <Footer>
        <p className="text-center text-ui text-muted-foreground">
          No prompt? Check your phone has signal, then send it again.
        </p>
        <Button variant="outline" size="lg" className="h-12 w-full text-body">
          Send the request again
        </Button>
        <Button variant="link" className="text-body">
          Use a different number
        </Button>
      </Footer>
    </Shell>
  );
}

/* ---------------------------------------------------------------- 3. Success */

export function CheckoutSuccess({
  merchant,
  amount,
  description,
  phone,
  network,
  paidAt,
  reference,
}: {
  merchant: CheckoutMerchant;
  amount: number;
  description: string;
  phone: string;
  network: Network;
  paidAt: string;
  reference: string;
}) {
  const rows: [string, React.ReactNode][] = [
    ["For", description],
    [
      "Paid from",
      <span key="p" className="amount">
        {phone}
      </span>,
    ],
    ["Network", networkName[network]],
    ["Date", paidAt],
    [
      "Reference",
      <span key="r" className="font-mono text-code">
        {reference}
      </span>,
    ],
  ];
  return (
    <Shell>
      {/* The one orchestrated motion in the product: a calm fade-in of the confirmation. */}
      <div className="grid justify-items-center gap-3 px-6 pt-12 text-center animate-in fade-in-0 zoom-in-95 duration-500 motion-reduce:animate-none">
        <span className="flex size-16 items-center justify-center rounded-full bg-success-soft">
          <Check className="size-7 text-success" aria-hidden />
        </span>
        <h1 className="text-title">Payment received</h1>
        <Amount value={amount} size="display" />
        <p className="text-ui text-muted-foreground">Paid to {merchant.name}</p>
      </div>
      <div className="px-6 pt-6">
        <dl className="rounded-xl border border-border bg-card px-5">
          {rows.map(([label, value], i) => (
            <div
              key={label}
              className={cn(
                "flex justify-between gap-4 py-3.5 text-ui",
                i > 0 && "border-t border-border",
              )}
            >
              <dt className="text-muted-foreground">{label}</dt>
              <dd className="text-right">{value}</dd>
            </div>
          ))}
        </dl>
        <p className="mt-4 text-center text-ui text-muted-foreground">
          We&apos;ve sent this receipt to your phone by SMS.
        </p>
      </div>
      <Footer>
        <Button size="lg" className="h-12 w-full text-body">
          Back to {merchant.name}
        </Button>
        <Button variant="link" className="text-body">
          Download receipt
        </Button>
      </Footer>
    </Shell>
  );
}

/* ---------------------------------------------------------------- 4. Failed */

export function CheckoutFailed({
  merchant,
  amount,
  network,
}: {
  merchant: CheckoutMerchant;
  amount: number;
  network: Network;
}) {
  return (
    <Shell>
      <MiniHeader merchant={merchant} amount={amount} />
      <div className="grid justify-items-center gap-3 px-6 pt-12 text-center">
        <span className="flex size-16 items-center justify-center rounded-full bg-destructive-soft">
          <X className="size-7 text-destructive" aria-hidden />
        </span>
        <h1 className="text-title">Payment didn&apos;t go through</h1>
        <p className="text-body text-muted-foreground">
          The request wasn&apos;t approved in time, so nothing was taken from your account.
        </p>
      </div>
      <div className="px-6 pt-6">
        <div className="rounded-xl border border-border bg-card p-5">
          <p className="text-body font-medium">Before you try again</p>
          <ul className="mt-2 grid list-disc gap-1 pl-5 text-ui text-muted-foreground">
            <li>Keep your phone unlocked and nearby.</li>
            <li>
              Check you have at least UGX {amount.toLocaleString("en-UG")} on{" "}
              {networkShort[network]}.
            </li>
            <li>Enter your PIN within 3 minutes.</li>
          </ul>
        </div>
      </div>
      <Footer>
        <Button size="lg" className="h-12 w-full text-body">
          Try again
        </Button>
        <Button variant="link" className="text-body">
          Use a different number
        </Button>
      </Footer>
    </Shell>
  );
}
