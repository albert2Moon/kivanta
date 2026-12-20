import { ChevronDown } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";

import { ImagePlaceholder } from "@/components/kivanta/image-placeholder";
import {
  CodePanel,
  collectionRequestExample,
  container,
  CtaLink,
  EarlyAccessNote,
} from "@/components/marketing/blocks";
import { Phone } from "@/components/marketing/phone";
import {
  ApproveScreen,
  approveSummary,
  DashboardScreen,
  dashboardSummary,
  PayLinkScreen,
  payLinkSummary,
  ReceiptScreen,
  receiptSummary,
  SmsReceiptScreen,
  smsSummary,
} from "@/components/marketing/phone-screens";
import { Button } from "@/components/ui/button";
import { ProviderTile } from "@/components/checkout/checkout";
import { pageMetadata } from "@/lib/metadata";
import { publicEnv } from "@/lib/public-env";
import { holdLine, site } from "@/lib/site";

export const metadata: Metadata = pageMetadata({
  title: "Kivanta: get paid with MTN and Airtel mobile money",
  absoluteTitle: true,
  description:
    "Send a payment link, show a QR code or share an invoice. Your customer pays from their phone with MTN or Airtel, and every payment lands in one dashboard.",
  path: "/",
});

export default function HomePage() {
  return (
    <>
      <Hero />
      <Networks />
      <HowItWorks />
      <WhyNotMerchantCode />
      <Everything />
      {publicEnv.showAudienceSection ? <WhoItsFor /> : null}
      <ForDevelopers />
      <MoneyAndQuestions />
      <Trust />
      <FinalCta />
    </>
  );
}

const link = "text-primary underline underline-offset-4";

function Hero() {
  return (
    <section
      className={`${container} grid items-center gap-12 pt-12 pb-16 sm:pt-20 lg:grid-cols-2`}
    >
      <div>
        <h1 className="max-w-prose text-display">Get paid with MTN and Airtel mobile money</h1>
        <p className="mt-5 max-w-prose text-body text-muted-foreground">
          Send a payment link, show a QR code or share an invoice. Your customer pays from their
          phone, and MTN and Airtel payments arrive in one dashboard, so you never check two phones
          again.
        </p>
        <p className="mt-3 max-w-prose text-ui text-muted-foreground">{holdLine}</p>
        <div className="mt-8 flex flex-wrap gap-3">
          <CtaLink href="/auth/register">Get early access</CtaLink>
          <Button
            size="lg"
            variant="outline"
            className="h-11 px-5"
            render={<a href="#how-it-works" />}
            nativeButton={false}
          >
            See how it works
          </Button>
        </div>
        <EarlyAccessNote className="mt-5" />
      </div>
      <HeroVisual />
    </section>
  );
}

function HeroVisual() {
  return (
    <div className="w-full justify-self-center lg:w-auto lg:justify-self-end">
      {/* Desktop: two phones, the customer's SMS receipt leaning behind the payment receipt. */}
      <div className="relative hidden h-[640px] w-[470px] lg:block">
        <div className="absolute top-0 right-0 rotate-[9deg]">
          <Phone size="md" summary={smsSummary}>
            <SmsReceiptScreen />
          </Phone>
        </div>
        <div className="absolute bottom-0 left-0 -rotate-[3deg]">
          <Phone size="md" summary={receiptSummary}>
            <ReceiptScreen />
          </Phone>
        </div>
      </div>
      {/* Mobile: the top of one phone. */}
      <div className="grid justify-items-center lg:hidden">
        <Phone crop="top" size="lg" summary={receiptSummary}>
          <ReceiptScreen />
        </Phone>
      </div>
    </div>
  );
}

function Networks() {
  return (
    <section aria-label="Supported networks" className="border-y border-border bg-card">
      <div
        className={`${container} grid gap-2 py-6 sm:flex sm:flex-wrap sm:items-center sm:gap-x-6`}
      >
        <span className="text-ui text-muted-foreground">Your customers pay with</span>
        <ul className="flex flex-wrap gap-x-6 gap-y-2">
          <li className="flex items-center gap-3 text-ui font-medium">
            <ProviderTile network="mtn" className="size-12" /> MTN Mobile Money
          </li>
          <li className="flex items-center gap-3 text-ui font-medium">
            <ProviderTile network="airtel" className="size-12" /> Airtel Money
          </li>
        </ul>
      </div>
    </section>
  );
}

function HowItWorks() {
  const steps = [
    {
      title: "Create a payment link or invoice",
      text: "Type the amount and what it's for. Share the link on WhatsApp or by SMS, or print the QR code.",
      phone: (
        <Phone crop="top" size="md" summary={payLinkSummary}>
          <PayLinkScreen />
        </Phone>
      ),
    },
    {
      title: "Your customer pays from their phone",
      text: "They approve with their mobile money PIN. Customers with any phone can pay: send a link to smartphones, or send a payment request straight to a number.",
      phone: (
        <Phone crop="top" size="md" summary={approveSummary}>
          <ApproveScreen />
        </Phone>
      ),
    },
    {
      title: "You see it straight away",
      text: "The payment shows in your dashboard as soon as the network confirms it, and your customer can get an SMS receipt.",
      note: holdLine,
      phone: (
        <Phone crop="top" size="md" summary={smsSummary}>
          <SmsReceiptScreen />
        </Phone>
      ),
    },
  ];
  return (
    <section id="how-it-works" aria-labelledby="how-title" className="scroll-mt-20 py-16 sm:py-20">
      <div className={container}>
        <h2 id="how-title" className="text-title">
          How it works
        </h2>
        <p className="mt-2 max-w-prose text-body text-muted-foreground">
          No app for your customer to download, no card machine, no developer needed.
        </p>
        <ol className="mt-10 grid gap-6 md:grid-cols-3">
          {steps.map((s, i) => (
            <li key={s.title} className="overflow-hidden rounded-xl border border-border bg-card">
              <div className="flex justify-center bg-muted px-4 pt-6">{s.phone}</div>
              <div className="p-5">
                <span className="amount text-ui font-medium text-primary">{i + 1}</span>
                <h3 className="mt-1 text-heading">{s.title}</h3>
                <p className="mt-1 text-ui text-muted-foreground">{s.text}</p>
                {s.note ? (
                  <p className="mt-3 text-caption text-muted-foreground">{s.note}</p>
                ) : null}
              </div>
            </li>
          ))}
        </ol>
      </div>
    </section>
  );
}

function WhyNotMerchantCode() {
  const points = [
    {
      title: "Both networks in one dashboard",
      text: "MTN and Airtel payments side by side, with one total for the day.",
    },
    {
      title: "Payment links for sales away from the counter",
      text: "Send a link on WhatsApp and get paid for orders, deliveries and bookings.",
    },
    {
      title: "Receipts, invoices and reports",
      text: "Receipts for your customers, invoices with your name on them, and reports your accountant can download.",
    },
  ];
  return (
    <section aria-labelledby="why-title" className="border-t border-border bg-card py-16 sm:py-20">
      <div className={container}>
        <h2 id="why-title" className="text-title">
          Why not just a merchant code?
        </h2>
        <ul className="mt-10 grid gap-x-10 gap-y-8 md:grid-cols-3">
          {points.map((p) => (
            <li key={p.title} className="border-t border-border pt-5">
              <h3 className="text-heading">{p.title}</h3>
              <p className="mt-1.5 text-body text-muted-foreground">{p.text}</p>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

function Everything() {
  const items = [
    {
      title: "Payment links and QR codes",
      text: "Send a link for any amount, or print one QR code for your counter. Customers pay without asking for your number.",
    },
    { title: "Invoices", text: "Bill a client with your name on it, and see when it's paid." },
    {
      title: "SMS and email receipts",
      text: "Receipts for your customers. SMS receipts use SMS credits; Growth and Scale include some every month.",
    },
    {
      title: "Reports for your accountant",
      text: "See what came in today, this week or this month, and download it.",
    },
  ];
  return (
    <section aria-labelledby="everything-title" className="border-t border-border py-16 sm:py-20">
      <div className={container}>
        <h2 id="everything-title" className="text-title">
          Everything you need to collect payments
        </h2>
        <p className="mt-2 text-body text-muted-foreground">
          One dashboard for every way your customers pay you.
        </p>
        <ul className="mt-10 grid gap-x-10 gap-y-8 sm:grid-cols-2 lg:grid-cols-4">
          {items.map((item) => (
            <li key={item.title} className="border-t border-border pt-5">
              <h3 className="text-heading">{item.title}</h3>
              <p className="mt-1 text-ui text-muted-foreground">{item.text}</p>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

/** Hidden by NEXT_PUBLIC_SHOW_AUDIENCE_SECTION until real photography exists. */
function WhoItsFor() {
  const groups = [
    { title: "Shops and market traders", photo: "Photo to come: shopkeeper at counter" },
    { title: "Online sellers", photo: "Photo to come: online seller packing orders" },
    { title: "Schools and clinics", photo: "Photo to come: school bursar's office" },
    { title: "Service businesses", photo: "Photo to come: salon owner with client" },
  ];
  return (
    <section aria-labelledby="who-title" className="border-t border-border py-16 sm:py-20">
      <div className={container}>
        <h2 id="who-title" className="text-title">
          Made for businesses like yours
        </h2>
        <p className="mt-2 text-body text-muted-foreground">
          From a market stall to a school collecting fees.
        </p>
        <ul className="mt-10 grid gap-6 sm:grid-cols-2 lg:grid-cols-4">
          {groups.map((g) => (
            <li key={g.title} className="grid gap-3">
              <ImagePlaceholder label={g.photo} ratio="4/3" />
              <h3 className="text-heading">{g.title}</h3>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

function ForDevelopers() {
  return (
    <section aria-labelledby="dev-title" className={`${container} pt-16 pb-16 sm:pb-20`}>
      <div className="grid items-center gap-10 rounded-2xl bg-graphite-900 p-8 text-graphite-100 md:p-12 lg:grid-cols-2">
        <div>
          <h2 id="dev-title" className="text-title text-graphite-50">
            Building an app? One API for MTN and Airtel.
          </h2>
          <p className="mt-3 text-body text-graphite-300">
            Test keys from day one, signed webhooks for every payment, and an OpenAPI spec for your
            client.
          </p>
          <Button
            size="lg"
            variant="outline"
            className="mt-6 hidden h-11 px-5 text-foreground lg:inline-flex"
            render={<Link href="/developers" />}
            nativeButton={false}
          >
            Read the developer docs
          </Button>
          <Link
            href="/developers"
            className="mt-4 inline-flex min-h-11 items-center text-body font-medium text-graphite-50 underline underline-offset-4 lg:hidden"
          >
            See the API
          </Link>
        </div>
        <div className="dark hidden min-w-0 text-foreground lg:block">
          <CodePanel title="Create a collection request" method="POST" preview>
            {collectionRequestExample}
          </CodePanel>
        </div>
      </div>
    </section>
  );
}

function MoneyAndQuestions() {
  const faq: { q: string; a: React.ReactNode }[] = [
    {
      q: "Do I need a developer?",
      a: "No. Create an account, add your business details and start sending payment links from the dashboard.",
    },
    {
      q: "How do I receive the money?",
      a: "Customers pay with MTN Mobile Money or Airtel Money. Kivanta holds each payment for up to 48 hours (24 hours once your business is established), then pays it out to the MTN Mobile Money or Airtel Money number you choose, minus our fee. Your Balance page shows every payment and when it will be paid out.",
    },
    {
      q: "What does it cost?",
      a: (
        <>
          Free to start, with a small fee on each payment you receive. Paid plans lower the fee and
          add more branches and team members.{" "}
          <Link className={link} href="/pricing">
            See pricing
          </Link>
          .
        </>
      ),
    },
    {
      q: "Does my customer get an SMS receipt?",
      a: "If you turn SMS receipts on. Each SMS uses SMS credits: Growth and Scale include credits every month, and on any plan you can buy SMS bundles.",
    },
    {
      q: "When can I start?",
      a: "You can create your account and add your business details today. Receiving payments opens once MTN and Airtel certification is complete; we'll email you.",
    },
  ];
  return (
    <section
      aria-labelledby="money-title"
      className="border-t border-border bg-card py-16 sm:py-20"
    >
      <div className={`${container} grid gap-10 lg:grid-cols-[1fr_1.3fr]`}>
        <div>
          <h2 id="money-title" className="text-title">
            Your money, paid out to your number
          </h2>
          <p className="mt-3 max-w-prose text-body text-muted-foreground">{holdLine}</p>
          <p className="mt-3 max-w-prose text-body text-muted-foreground">
            Every payment has a record you can check and download.
          </p>
        </div>
        <div className="divide-y divide-border border-y border-border">
          {faq.map((item, i) => (
            <details key={item.q} className="group" open={i === 0}>
              <summary className="flex min-h-11 cursor-pointer list-none items-center justify-between gap-4 rounded-md py-3 text-body font-medium outline-none focus-visible:ring-3 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
                {item.q}
                <ChevronDown
                  className="size-4 shrink-0 text-muted-foreground transition-transform group-open:rotate-180 motion-reduce:transition-none"
                  aria-hidden
                />
              </summary>
              <div className="pb-4 text-body text-muted-foreground">{item.a}</div>
            </details>
          ))}
        </div>
      </div>
    </section>
  );
}

/** Only facts the founder has confirmed are shown; unconfirmed rows are left out. */
function Trust() {
  const facts = [
    {
      label: "Who we are",
      value: site.legalName
        ? `${site.legalName}${site.registrationNumber ? `, company number ${site.registrationNumber}` : ""}`
        : `${site.name}, based in ${site.city}.`,
    },
    site.licence ? { label: "Licence", value: site.licence } : null,
    site.heldFundsLocation
      ? { label: "Where your money is held", value: site.heldFundsLocation }
      : null,
  ].filter((f): f is { label: string; value: string } => f !== null);
  return (
    <section aria-labelledby="trust-title" className="border-t border-border py-16 sm:py-20">
      <div className={`${container} grid gap-10 lg:grid-cols-[1fr_1.3fr]`}>
        <div>
          <h2 id="trust-title" className="text-title">
            Who looks after your money
          </h2>
          <p className="mt-3 max-w-prose text-body text-muted-foreground">
            Kivanta holds each payment for up to 48 hours before paying it out to your number.
          </p>
        </div>
        <dl className="grid gap-x-10 gap-y-6 sm:grid-cols-2">
          {facts.map((f) => (
            <div key={f.label} className="border-t border-border pt-4">
              <dt className="text-ui font-medium">{f.label}</dt>
              <dd className="mt-1 text-body text-muted-foreground">{f.value}</dd>
            </div>
          ))}
          <div className="border-t border-border pt-4">
            <dt className="text-ui font-medium">Talk to a person</dt>
            <dd className="mt-1 text-body text-muted-foreground">
              <a className={link} href={`mailto:${site.supportEmail}`}>
                {site.supportEmail}
              </a>
              <br />
              <a className={link} href={`tel:+${site.supportPhoneIntl}`}>
                {site.supportPhone}
              </a>{" "}
              (calls and WhatsApp)
            </dd>
          </div>
          <div className="border-t border-border pt-4 sm:col-span-2">
            <dt className="text-ui font-medium">The rules</dt>
            <dd className="mt-1 text-body text-muted-foreground">
              {site.legalPagesFinal ? (
                <>
                  How payments, holds and payouts work is set out in our{" "}
                  <Link className={link} href="/terms">
                    terms
                  </Link>{" "}
                  and{" "}
                  <Link className={link} href="/privacy">
                    privacy notice
                  </Link>
                  .
                </>
              ) : (
                "Our terms and privacy notice are being finalised and will be published before payments go live."
              )}
            </dd>
          </div>
        </dl>
      </div>
    </section>
  );
}

function FinalCta() {
  return (
    <section className={`${container} py-16 sm:py-20`}>
      <div className="grid overflow-hidden rounded-2xl border border-border bg-card lg:grid-cols-2">
        <div className="flex flex-col justify-center p-8 md:p-12">
          <h2 className="text-title">Start accepting mobile money</h2>
          <p className="mt-3 max-w-prose text-body text-muted-foreground">
            Join early access and we&apos;ll set up your business when collections go live. No card
            machine needed.
          </p>
          <div className="mt-6 flex flex-wrap gap-3">
            <CtaLink href="/auth/register">Get early access</CtaLink>
            <CtaLink href="/contact" variant="outline">
              Talk to us
            </CtaLink>
          </div>
          <p className="mt-4 text-ui text-muted-foreground">
            You create an account and add your business details. Payments open once MTN and Airtel
            certification is complete, and we&apos;ll email you when they do.
          </p>
        </div>
        <div className="flex justify-center bg-muted px-6 pt-10">
          <Phone crop="top" size="md" summary={dashboardSummary}>
            <DashboardScreen />
          </Phone>
        </div>
      </div>
    </section>
  );
}
