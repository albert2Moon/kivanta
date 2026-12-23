/**
 * Screens shown inside <Phone>, designed at 390px wide. Built from the real
 * checkout components where one exists, so they stay accurate. Names, numbers
 * and amounts are illustrative and consistent with each other: two payments
 * today (UGX 45,000 and UGX 210,000).
 */
import { Download, QrCode } from "lucide-react";

import {
  ProviderTile,
  CheckoutPay,
  CheckoutSuccess,
  CheckoutWaiting,
  type CheckoutMerchant,
} from "@/components/checkout/checkout";
import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import { QrSvg } from "@/components/marketing/qr-svg";
import { siteUrl } from "@/lib/site";

export const sampleMerchant: CheckoutMerchant = {
  name: "Mama Nalongo's Shop",
  location: "Kisenyi, Kampala",
  verified: true,
};
const phone = "772 418 093";
const reference = "KV-48213";

/** The SMS receipt text, word for word as Kivanta sends it. */
export const sampleReceiptSms = `${sampleMerchant.name}: payment of UGX 45,000 received. Ref ${reference}. Thank you.`;

/** 1. Payment received (customer's receipt). */
export const ReceiptScreen = () => (
  <CheckoutSuccess
    merchant={sampleMerchant}
    amount={45000}
    description="School shoes, size 34"
    phone={`+256 ${phone}`}
    network="mtn"
    paidAt="17 Dec 2026, 13:21"
    reference={reference}
  />
);
export const receiptSummary =
  "Example receipt: UGX 45,000 paid to Mama Nalongo's Shop from an MTN number for school shoes, size 34.";

/** 2. Approve on your phone. */
export const ApproveScreen = () => (
  <CheckoutWaiting
    merchant={sampleMerchant}
    amount={45000}
    phone={`+256 ${phone}`}
    network="mtn"
    expiresIn="2:41"
  />
);
export const approveSummary =
  "Example: the customer is asked to approve UGX 45,000 with their MTN Mobile Money PIN.";

/** 3. The SMS receipt the customer gets. */
export function SmsReceiptScreen() {
  return (
    <div className="flex h-full flex-col bg-background">
      <div className="flex items-center gap-3 border-b border-border bg-card px-6 py-4">
        <span className="flex size-10 items-center justify-center rounded-full bg-muted text-ui font-medium">
          MN
        </span>
        <div>
          <p className="text-body font-medium">{sampleMerchant.name}</p>
          <p className="text-caption text-muted-foreground">Text message</p>
        </div>
      </div>
      <div className="grid gap-3 px-6 py-6">
        <p className="text-center text-caption text-muted-foreground">Today 13:21</p>
        <p className="max-w-[85%] rounded-xl rounded-bl-sm border border-border bg-card p-4 text-body">
          {sampleReceiptSms}
        </p>
      </div>
    </div>
  );
}
export const smsSummary = `Example SMS receipt: "${sampleReceiptSms}"`;

/** 4. Payment link, opened by the customer. */
export const PayLinkScreen = () => (
  <CheckoutPay
    merchant={sampleMerchant}
    amount={45000}
    description="School shoes, size 34"
    phone={phone}
    network="mtn"
  />
);
export const payLinkSummary =
  "Example payment link: Mama Nalongo's Shop asks for UGX 45,000 for school shoes; the customer enters their number.";

/** 5. The seller's dashboard. */
export function DashboardScreen() {
  const payments = [
    { what: "School shoes, size 34", from: "+256 772 418 093", amount: 45000, time: "13:21" },
    { what: "Sugar 50kg", from: "+256 706 318 552", amount: 210000, time: "11:04" },
  ];
  return (
    <div className="flex h-full flex-col bg-background">
      <div className="border-b border-border bg-card px-6 py-4">
        <p className="text-body font-medium">{sampleMerchant.name}</p>
        <p className="text-caption text-muted-foreground">Collections</p>
      </div>
      <div className="px-6 pt-6">
        <p className="text-ui text-muted-foreground">Today so far</p>
        <Amount value={255000} size="display" className="mt-1" />
        <p className="mt-1 text-ui text-muted-foreground">From 2 payments</p>
      </div>
      <ul className="mx-6 mt-6 rounded-xl border border-border bg-card px-5">
        {payments.map((p, i) => (
          <li key={p.what} className={i > 0 ? "border-t border-border py-4" : "py-4"}>
            <div className="flex items-baseline justify-between gap-3">
              <span className="truncate text-ui font-medium">{p.what}</span>
              <Amount value={p.amount} />
            </div>
            <div className="mt-1 flex items-center justify-between gap-3 text-caption text-muted-foreground">
              <span className="amount">
                {p.from} · {p.time}
              </span>
              <TransactionStatusBadge status="successful" className="text-caption" />
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
export const dashboardSummary =
  "Example dashboard: UGX 255,000 collected today from 2 payments, both successful.";

/** 6. Payout sent to the seller's mobile money number. */
export function PayoutScreen() {
  return (
    <div className="flex h-full flex-col bg-background">
      <div className="border-b border-border bg-card px-6 py-4">
        <p className="text-body font-medium">{sampleMerchant.name}</p>
        <p className="text-caption text-muted-foreground">Balance</p>
      </div>
      <div className="px-6 pt-8">
        <TransactionStatusBadge status="successful" />
        <p className="mt-3 text-title">Payout sent</p>
        <Amount value={245850} size="display" className="mt-2" />
        <p className="mt-2 text-ui text-muted-foreground">
          To your MTN Mobile Money number <span className="amount">+256 772 418 093</span>
        </p>
      </div>
      <dl className="mx-6 mt-6 rounded-xl border border-border bg-card px-5 text-ui">
        {[
          ["Collected", <Amount key="c" value={255000} />],
          ["Kivanta fee (3%)", <Amount key="f" value={7650} />],
          ["Payout fee", <Amount key="p" value={1500} />],
        ].map(([label, value], i) => (
          <div
            key={label as string}
            className={
              i > 0
                ? "flex justify-between border-t border-border py-3.5"
                : "flex justify-between py-3.5"
            }
          >
            <dt className="text-muted-foreground">{label}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      <p className="mx-6 mt-3 text-caption text-muted-foreground">
        The network&apos;s own transfer fee, if any, is taken by the network.
      </p>
    </div>
  );
}
export const payoutSummary =
  "Example payout: UGX 245,850 sent to the seller's MTN Mobile Money number after Kivanta's 3% fee and a UGX 1,500 payout fee.";

/**
 * The phone's camera pointed at a printed counter sign. The code is real and
 * scannable: it opens Kivanta's payments page (never a fake checkout).
 */
export function QrScreen() {
  return (
    <div className="relative flex h-full flex-col items-center overflow-hidden bg-graphite-900 pt-2">
      {/* The counter and the printed sign, seen through the camera. */}
      <div className="absolute inset-x-0 bottom-0 h-2/5 bg-graphite-800" />
      <div className="relative mt-1 w-[290px] -rotate-2 rounded-2xl bg-graphite-50 px-6 pt-5 pb-4 text-center text-graphite-950 shadow-[0_18px_40px_rgb(0_0_0/0.45)]">
        <p className="text-caption font-medium tracking-wide text-graphite-600 uppercase">
          Scan to pay
        </p>
        <p className="mt-1 text-heading">{sampleMerchant.name}</p>
        <p className="text-caption text-graphite-600">{sampleMerchant.location}</p>
        <div className="relative mx-auto mt-4 w-[176px]">
          <QrSvg value={`${siteUrl}/payments`} className="block size-[176px]" />
          {/* Camera viewfinder corners around the code. */}
          {[
            "-top-3 -left-3 border-t-4 border-l-4 rounded-tl-xl",
            "-top-3 -right-3 border-t-4 border-r-4 rounded-tr-xl",
            "-bottom-3 -left-3 border-b-4 border-l-4 rounded-bl-xl",
            "-bottom-3 -right-3 border-b-4 border-r-4 rounded-br-xl",
          ].map((c) => (
            <span key={c} className={`absolute size-8 border-primary ${c}`} />
          ))}
        </div>
        <div className="mt-5 flex items-center justify-center gap-2">
          <ProviderTile network="mtn" className="size-7" />
          <ProviderTile network="airtel" className="size-7" />
          <span className="text-caption text-graphite-600">MTN MoMo · Airtel Money</span>
        </div>
      </div>
      {/* The link prompt the camera shows once it reads the code. */}
      <div className="relative mt-4 flex w-[320px] items-center gap-3 rounded-2xl bg-graphite-50/95 px-4 py-3 text-left text-graphite-950 shadow-[0_8px_24px_rgb(0_0_0/0.35)]">
        <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground">
          <QrCode className="size-5" aria-hidden />
        </span>
        <span className="min-w-0">
          <span className="block truncate text-ui font-medium">Pay {sampleMerchant.name}</span>
          <span className="block truncate text-caption text-graphite-600">
            {new URL(siteUrl).host}/pay
          </span>
        </span>
      </div>
      {/* Shutter. */}
      <span className="absolute bottom-9 size-16 rounded-full border-4 border-graphite-50 bg-graphite-50/20" />
    </div>
  );
}
export const qrSummary =
  "Example: a phone camera scanning the printed QR code on Mama Nalongo's Shop's counter, ready to pay with MTN MoMo or Airtel Money.";

/** An invoice the customer can pay from their phone. */
export function InvoiceScreen() {
  const lines = [
    ["School shoes, size 34", 45000],
    ["School bag", 35000],
  ] as const;
  return (
    <div className="flex h-full flex-col bg-background">
      <div className="border-b border-border bg-card px-6 py-4">
        <p className="text-body font-medium">{sampleMerchant.name}</p>
        <p className="text-caption text-muted-foreground">Invoice INV-0042 · Due 31 Jan 2027</p>
      </div>
      <dl className="mx-6 mt-6 rounded-xl border border-border bg-card px-5 text-ui">
        {lines.map(([label, value], i) => (
          <div
            key={label}
            className={
              i > 0
                ? "flex justify-between border-t border-border py-3.5"
                : "flex justify-between py-3.5"
            }
          >
            <dt>{label}</dt>
            <dd>
              <Amount value={value} />
            </dd>
          </div>
        ))}
        <div className="flex justify-between border-t border-border py-3.5 font-medium">
          <dt>Total</dt>
          <dd>
            <Amount value={80000} />
          </dd>
        </div>
      </dl>
      <div className="mx-6 mt-6 grid gap-3">
        <span className="flex h-12 items-center justify-center rounded-md bg-primary text-body font-medium text-primary-foreground">
          Pay UGX 80,000
        </span>
        <span className="flex items-center justify-center gap-2 text-ui text-primary">
          <Download className="size-4" aria-hidden /> Download PDF
        </span>
      </div>
    </div>
  );
}
export const invoiceSummary =
  "Example invoice: Mama Nalongo's Shop bills UGX 80,000 for school shoes and a bag, with a button to pay by mobile money.";
