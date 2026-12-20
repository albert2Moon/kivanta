import type { Metadata } from "next";

import { ImagePlaceholder } from "@/components/kivanta/image-placeholder";
import { CtaLink, EarlyAccessNote } from "@/components/marketing/blocks";
import {
  HeroVisual,
  ImagePanel,
  NetworkName,
  PayScreen,
  PhoneFrame,
  SmsInboxScreen,
  SuccessScreen,
  WaitingScreen,
} from "@/components/marketing/product-visuals";
import {
  Accordion,
  AccordionContent,
  AccordionItem,
  AccordionTrigger,
} from "@/components/ui/accordion";
import { Button } from "@/components/ui/button";
import { publicEnv } from "@/lib/public-env";

export const metadata: Metadata = {
  title: { absolute: "Kivanta: get paid with MTN and Airtel mobile money" },
  description:
    "Send a payment link, show a QR code or share an invoice. Your customer pays from their phone, and you both get a confirmation by SMS.",
};

const container = "mx-auto max-w-6xl px-6 lg:px-8";

export default function HomePage() {
  return (
    <>
      <Hero />
      <Networks />
      <HowItWorks />
      <Everything />
      {publicEnv.showAudienceSection ? <WhoItsFor /> : null}
      <ForDevelopers />
      <MoneyAndQuestions />
      <Trust />
      <FinalCta />
    </>
  );
}

function Hero() {
  return (
    <section className={`${container} grid items-center gap-12 py-14 sm:py-20 lg:grid-cols-2`}>
      <div>
        <h1 className="max-w-prose text-display">Get paid with MTN and Airtel mobile money</h1>
        <p className="mt-5 max-w-prose text-body text-muted-foreground">
          Send a payment link, show a QR code or share an invoice. Your customer pays from their
          phone, and you both get a confirmation by SMS. MTN and Airtel payments arrive in one
          place, so you never check two phones again.
        </p>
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

function Networks() {
  return (
    <section aria-label="Supported networks" className="border-y border-border bg-card">
      <div className={`${container} flex flex-wrap items-center gap-x-6 gap-y-3 py-6`}>
        <span className="text-ui text-muted-foreground">Your customers pay with</span>
        <NetworkName>MTN Mobile Money</NetworkName>
        <NetworkName>Airtel Money</NetworkName>
        <span className="text-ui text-muted-foreground">
          More networks and countries to follow.
        </span>
      </div>
    </section>
  );
}

function HowItWorks() {
  const steps = [
    {
      title: "Create a payment link or invoice",
      text: "Type the amount and what it's for. Share the link on WhatsApp, by SMS or print the QR code.",
      screen: <PayScreen />,
    },
    {
      title: "Your customer pays from their phone",
      text: "They approve with their mobile money PIN. Customers with any phone can pay: send a link to smartphones, or send a payment request straight to a number.",
      screen: <WaitingScreen />,
    },
    {
      title: "You're notified straight away",
      text: "An SMS and email confirm it, and the payment appears in your dashboard with a receipt.",
      screen: <SmsInboxScreen />,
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
              <ImagePanel decorative className="aspect-[4/3] items-start rounded-none pt-6">
                <div>
                  <PhoneFrame scale={0.46}>{s.screen}</PhoneFrame>
                </div>
              </ImagePanel>
              <div className="p-5">
                <span className="amount text-ui font-medium text-primary">{i + 1}</span>
                <h3 className="mt-1 text-heading">{s.title}</h3>
                <p className="mt-1 text-ui text-muted-foreground">{s.text}</p>
              </div>
            </li>
          ))}
        </ol>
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
    {
      title: "Invoices",
      text: "Bill a client with your name on it, and see when it's paid.",
    },
    {
      title: "SMS and email receipts",
      text: "Every payment confirmed to you and your customer, automatically.",
    },
    {
      title: "Reports for your accountant",
      text: "See what came in today, this week or this month, and download it.",
    },
  ];
  return (
    <section
      aria-labelledby="everything-title"
      className="border-t border-border bg-card py-16 sm:py-20"
    >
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
              <h3 className="text-body font-medium">{item.title}</h3>
              <p className="mt-1 text-ui text-muted-foreground">{item.text}</p>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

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
    <section aria-labelledby="dev-title" className={`${container} pb-16 sm:pb-20`}>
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
            className="mt-6 h-11 px-5 text-foreground"
            render={<a href="/developers" />}
            nativeButton={false}
          >
            Read the developer docs
          </Button>
        </div>
        <pre className="min-w-0 overflow-x-auto rounded-lg border border-graphite-700 bg-graphite-950 p-5 font-mono text-code text-graphite-100">
          <code>{`GET /v1/credentials/introspect
Authorization: Bearer kv_test_...

{ "data": { "environment": "sandbox", "scopes": [] } }`}</code>
        </pre>
      </div>
    </section>
  );
}

function MoneyAndQuestions() {
  // ⚠️ Check this wording against the final settlement arrangement and legal advice before launch.
  const faq: { q: string; a: React.ReactNode }[] = [
    {
      q: "Do I need a developer?",
      a: "No. Create an account, add your business details and start sending payment links from the dashboard.",
    },
    {
      q: "How do I receive the money?",
      a: "Customers pay with mobile money. Kivanta holds each payment for 24 to 48 hours, then pays it out to the MTN Mobile Money number you choose, minus our fee. You can see every payment and when it becomes available on your Balance page.",
    },
    {
      q: "What does it cost?",
      a: (
        <>
          Free to start, with a small fee on each payment you receive. Paid plans lower the fee and
          add more branches and team members.{" "}
          <a className="text-primary underline-offset-4 hover:underline" href="/pricing">
            See pricing
          </a>
          .
        </>
      ),
    },
    {
      q: "When can I start?",
      a: "You can create your account and verify your business today. Receiving payments opens once the mobile money connections are certified; we'll let you know.",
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
          <p className="mt-3 max-w-prose text-body text-muted-foreground">
            Payments are held for 24 to 48 hours, then paid out to your MTN Mobile Money number.
            Every payment has a record you can check and download.
          </p>
        </div>
        <Accordion defaultValue={[faq[0]!.q]}>
          {faq.map((item) => (
            <AccordionItem key={item.q} value={item.q}>
              <AccordionTrigger className="text-body">{item.q}</AccordionTrigger>
              <AccordionContent className="text-body text-muted-foreground">
                {item.a}
              </AccordionContent>
            </AccordionItem>
          ))}
        </Accordion>
      </div>
    </section>
  );
}

/**
 * Who runs Kivanta and where held money sits. Every [PLACEHOLDER] needs the
 * confirmed legal wording before launch; never fill these in with guesses.
 */
function Trust() {
  const facts = [
    { label: "Company", value: "[PLACEHOLDER: registered legal entity and company number]" },
    { label: "Licence", value: "[PLACEHOLDER: licence wording and regulator]" },
    {
      label: "Where your money is held",
      value: "[PLACEHOLDER: the account held payments sit in during the 24 to 48 hours]",
    },
    { label: "Contact", value: "[PLACEHOLDER: phone number and support email]" },
  ];
  return (
    <section aria-labelledby="trust-title" className="border-t border-border py-16 sm:py-20">
      <div className={`${container} grid gap-10 lg:grid-cols-[1fr_1.3fr]`}>
        <div>
          <h2 id="trust-title" className="text-title">
            Who looks after your money
          </h2>
          <p className="mt-3 max-w-prose text-body text-muted-foreground">
            Kivanta holds each payment for 24 to 48 hours before paying it out. Here is who we are
            and where that money is kept in the meantime.
          </p>
        </div>
        <dl className="grid gap-x-10 gap-y-6 sm:grid-cols-2">
          {facts.map((f) => (
            <div key={f.label} className="border-t border-border pt-4">
              <dt className="text-ui font-medium">{f.label}</dt>
              <dd className="mt-1 text-body text-muted-foreground">{f.value}</dd>
            </div>
          ))}
          <div className="border-t border-border pt-4 sm:col-span-2">
            <dt className="text-ui font-medium">The rules</dt>
            <dd className="mt-1 text-body text-muted-foreground">
              How payments, holds and payouts work is set out in our{" "}
              <a className="text-primary underline-offset-4 hover:underline" href="/terms">
                terms
              </a>{" "}
              and{" "}
              <a className="text-primary underline-offset-4 hover:underline" href="/privacy">
                privacy notice
              </a>
              .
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
            You create an account and add your business details. Payments open once the mobile money
            connections are certified, and we&apos;ll email you when they do.
          </p>
        </div>
        <ImagePanel
          label="Illustration: the payment confirmation a customer sees"
          className="min-h-80 rounded-none"
        >
          <div className="translate-y-16">
            <PhoneFrame scale={0.55}>
              <SuccessScreen />
            </PhoneFrame>
          </div>
        </ImagePanel>
      </div>
    </section>
  );
}
