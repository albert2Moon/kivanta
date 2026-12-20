/**
 * Marketing illustrations built from the real checkout components, so they stay
 * accurate and on-brand. Sample names, numbers and amounts are illustrative.
 * Photography slots stay labelled placeholders until real photos are licensed.
 */
import { CircleCheck, MessageSquare } from "lucide-react";

import {
  CheckoutPay,
  CheckoutSuccess,
  CheckoutWaiting,
  type CheckoutMerchant,
} from "@/components/checkout/checkout";
import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import { cn } from "@/lib/utils";

export const sampleMerchant: CheckoutMerchant = {
  name: "Mama Nalongo's Shop",
  location: "Kisenyi, Kampala",
  verified: true,
};
const samplePhone = "772 418 093";

/** A phone showing a checkout screen, scaled from its real 420px layout. */
export function PhoneFrame({
  children,
  className,
  scale = 0.62,
}: {
  children: React.ReactNode;
  className?: string;
  scale?: number;
}) {
  return (
    <div className={cn("w-fit rounded-2xl border border-border bg-graphite-900 p-2", className)}>
      <div
        className="overflow-hidden rounded-xl bg-background"
        style={{ width: 420 * scale, height: 820 * scale }}
      >
        <div
          style={{ zoom: scale, width: 420, height: 820 }}
          className="pointer-events-none select-none"
          aria-hidden
          // The real checkout's buttons and links are inside: keep them out of the tab order.
          inert
        >
          {children}
        </div>
      </div>
    </div>
  );
}

export const PayScreen = () => (
  <CheckoutPay
    merchant={sampleMerchant}
    amount={45000}
    description="School shoes, size 34"
    phone={samplePhone}
    network="mtn"
  />
);
export const WaitingScreen = () => (
  <CheckoutWaiting
    merchant={sampleMerchant}
    amount={45000}
    phone={`+256 ${samplePhone}`}
    network="mtn"
    expiresIn="2:41"
  />
);
export const SuccessScreen = () => (
  <CheckoutSuccess
    merchant={sampleMerchant}
    amount={45000}
    description="School shoes, size 34"
    phone={`+256 ${samplePhone}`}
    network="mtn"
    paidAt="17 Dec 2026, 13:21"
    reference="KV-48213"
  />
);

/** Image panel: the photo slot, with the product shown in it until photography exists. */
export function ImagePanel({
  children,
  label,
  decorative,
  className,
}: {
  children: React.ReactNode;
  /** What the illustration shows; leave out with `decorative` when nearby text says it. */
  label?: string;
  decorative?: boolean;
  className?: string;
}) {
  return (
    <div
      role={decorative ? undefined : "img"}
      aria-label={decorative ? undefined : label}
      aria-hidden={decorative || undefined}
      className={cn(
        "relative flex items-center justify-center overflow-hidden rounded-2xl bg-muted",
        className,
      )}
    >
      {children}
    </div>
  );
}

export function HeroVisual() {
  return (
    <ImagePanel
      label="Illustration: a customer's phone showing a UGX 45,000 MTN payment as successful, and the SMS the shop receives"
      className="w-full max-w-[460px] flex-col gap-4 justify-self-center py-6 sm:aspect-[4/5] sm:flex-row sm:py-0 lg:justify-self-end"
    >
      <PhoneFrame scale={0.6}>
        <SuccessScreen />
      </PhoneFrame>
      <div className="w-64 rounded-lg border border-border bg-card p-3 shadow-md sm:absolute sm:right-5 sm:bottom-5 sm:w-56">
        <div className="flex items-center justify-between text-caption text-muted-foreground">
          <span className="inline-flex items-center gap-1.5">
            <MessageSquare className="size-3.5" aria-hidden /> SMS to you, the seller
          </span>
          <span className="amount">13:21</span>
        </div>
        <Amount value={45000} size="display" className="mt-2" />
        <p className="mt-1.5 text-caption text-muted-foreground">
          You received UGX 45,000 from 0772 418 093 for School shoes, size 34. Ref KV-48213.
        </p>
        <TransactionStatusBadge status="successful" className="mt-2" />
      </div>
    </ImagePanel>
  );
}

/**
 * A network named in plain words. Swap for the licensed logo tile (small,
 * neutral, never recoloured) once MTN and Airtel have given permission.
 */
export function NetworkName({ children }: { children: React.ReactNode }) {
  return <span className="text-ui font-medium">{children}</span>;
}

export function SmsInboxScreen() {
  const messages = [
    "You received UGX 45,000 from 0772 418 093 for School shoes, size 34. Ref KV-48213.",
    "You received UGX 210,000 from 0706 318 552 for Payment link: Sugar 50kg. Ref KV-48190.",
    "Today so far: UGX 255,000 from 2 payments.",
  ];
  return (
    <div className="flex h-full flex-col bg-background">
      <div className="flex items-center gap-3 border-b border-border bg-card px-6 py-5">
        <span className="flex size-10 items-center justify-center rounded-full bg-primary text-ui font-medium text-primary-foreground">
          K
        </span>
        <div>
          <p className="text-body font-medium">Kivanta</p>
          <p className="text-caption text-muted-foreground">Payment alerts</p>
        </div>
      </div>
      <div className="grid gap-4 px-6 py-6">
        {messages.map((m) => (
          <p key={m} className="rounded-lg border border-border bg-card p-4 text-body">
            {m}
          </p>
        ))}
        <p className="inline-flex items-center gap-2 text-ui text-muted-foreground">
          <CircleCheck className="size-4 text-success" aria-hidden /> Also in your dashboard
        </p>
      </div>
    </div>
  );
}
