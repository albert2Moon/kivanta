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
    <div
      className={cn(
        "w-fit rounded-2xl border border-border bg-graphite-900 p-2 shadow-lg",
        className,
      )}
    >
      <div
        className="overflow-hidden rounded-xl bg-background"
        style={{ width: 420 * scale, height: 820 * scale }}
      >
        <div
          style={{ zoom: scale, width: 420, height: 820 }}
          className="pointer-events-none select-none"
          aria-hidden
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
  className,
}: {
  children: React.ReactNode;
  label: string;
  className?: string;
}) {
  return (
    <div
      role="img"
      aria-label={label}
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
      label="Illustration: a customer paying UGX 45,000 by MTN mobile money, and the SMS the shop receives"
      className="aspect-[4/5] w-full max-w-[460px] justify-self-center lg:justify-self-end"
    >
      <PhoneFrame scale={0.6}>
        <PayScreen />
      </PhoneFrame>
      <span className="absolute top-5 right-5 inline-flex items-center gap-2 rounded-md border border-border bg-card px-3 py-1.5 text-caption shadow-md">
        <span className="size-[7px] rounded-full bg-success" aria-hidden /> Payment confirmed
      </span>
      <div className="absolute right-5 bottom-5 w-56 rounded-lg border border-border bg-card p-3 shadow-md">
        <div className="flex items-center justify-between text-caption text-muted-foreground">
          <span className="inline-flex items-center gap-1.5">
            <MessageSquare className="size-3.5" aria-hidden /> SMS to you, the seller
          </span>
          <span className="amount">13:21</span>
        </div>
        <p className="mt-1.5 text-ui">You received UGX 45,000 from 0772 418 093 (MTN).</p>
      </div>
    </ImagePanel>
  );
}

/** Network logo slot; replace with the licensed logo. */
export function LogoSlot({ label }: { label: string }) {
  return (
    <span
      className="inline-flex h-9 items-center justify-center rounded-md bg-muted px-4 text-caption text-muted-foreground"
      role="img"
      aria-label={label}
    >
      {label}
    </span>
  );
}

export function SmsInboxScreen() {
  const messages = [
    "You received UGX 45,000 from 0772 418 093 for School shoes, size 34. Ref KV-48213.",
    "You received UGX 210,000 from 0706 318 552 for Payment link: Sugar 50kg. Ref KV-48190.",
    "Today so far: UGX 4,812,500 from 412 payments.",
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
