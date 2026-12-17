import type { Metadata } from "next";

import { ImagePlaceholder } from "@/components/kivanta/image-placeholder";
import { CodePanel, CtaLink, EarlyAccessNote, Section } from "@/components/marketing/blocks";
import {
  ApproveFragment,
  DoneFragment,
  HeroVisual,
  InvoiceFragment,
  PaymentLinkFragment,
  PaymentsListFragment,
  QrFragment,
  ReportFragment,
  SmsFragment,
} from "@/components/marketing/product-visuals";
import {
  Accordion,
  AccordionContent,
  AccordionItem,
  AccordionTrigger,
} from "@/components/ui/accordion";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";

export const metadata: Metadata = {
  title: { absolute: "Kivanta: get paid with MTN and Airtel mobile money" },
  description:
    "Send a payment link, show a QR code or share an invoice. Your customer pays from their phone, and you both get a confirmation by SMS.",
};

export default function HomePage() {
  return (
    <>
      <Hero />
      <HowItWorks />
      <WhatYouCanDo />
      <WhoItsFor />
      <ForDevelopers />
      <Trust />
      <Faq />
      <FinalCta />
    </>
  );
}

function Hero() {
  return (
    <div className="mx-auto grid max-w-6xl items-center gap-12 px-6 pt-14 pb-16 sm:pt-20 lg:grid-cols-[1.1fr_1fr] lg:px-8">
      <div>
        <h1 className="max-w-prose text-display">Get paid with MTN and Airtel mobile money</h1>
        <p className="mt-5 max-w-prose text-body text-muted-foreground">
          Send a payment link, show a QR code or share an invoice. Your customer pays from their
          phone, and you both get a confirmation by SMS.
        </p>
        <div className="mt-8 flex flex-wrap gap-3">
          <CtaLink href="/auth/register">Get early access</CtaLink>
          <Button
            size="lg"
            variant="outline"
            className="h-10 px-5"
            render={<a href="#how-it-works" />}
            nativeButton={false}
          >
            See how it works
          </Button>
        </div>
        <EarlyAccessNote className="mt-5" />
      </div>
      <HeroVisual />
    </div>
  );
}

function HowItWorks() {
  const steps = [
    { title: "Create a payment link or invoice", fragment: <PaymentLinkFragment /> },
    { title: "Your customer pays with mobile money", fragment: <ApproveFragment /> },
    { title: "You're notified and it shows in your dashboard", fragment: <DoneFragment /> },
  ];
  return (
    <Section id="how-it-works" title="How it works">
      <ol className="grid gap-8 md:grid-cols-3">
        {steps.map((s, i) => (
          <li key={s.title} className="grid content-start gap-4">
            <div className="flex items-baseline gap-3">
              <span className="amount text-heading text-muted-foreground">{i + 1}</span>
              <h3 className="text-heading">{s.title}</h3>
            </div>
            {s.fragment}
          </li>
        ))}
      </ol>
    </Section>
  );
}

function WhatYouCanDo() {
  const features = [
    {
      title: "Payment links",
      description: "Share a link by WhatsApp or SMS. Your customer taps it and pays.",
      visual: <PaymentLinkFragment />,
    },
    {
      title: "QR codes for your counter",
      description: "Print a code for your shop, stall or reception desk.",
      visual: <QrFragment />,
    },
    {
      title: "Invoices",
      description: "Send invoices for school fees, services or orders, each with a way to pay.",
      visual: <InvoiceFragment />,
    },
    {
      title: "Receipts and SMS alerts",
      description: "You and your customer get a message as soon as a payment arrives.",
      visual: <SmsFragment />,
    },
    {
      title: "Reports of every payment",
      description: "See who paid, how much and when, and export it for your accounts.",
      visual: <ReportFragment />,
    },
    {
      title: "Every payment in one list",
      description: "MTN and Airtel payments together, with a clear status for each one.",
      visual: <PaymentsListFragment />,
    },
  ];
  return (
    <Section
      id="features"
      title="What you can do"
      description="Everything you need to receive mobile money and keep your customers informed."
    >
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {features.map((f) => (
          <Card key={f.title}>
            <CardContent>{f.visual}</CardContent>
            <CardHeader>
              <CardTitle>{f.title}</CardTitle>
              <CardDescription>{f.description}</CardDescription>
            </CardHeader>
          </Card>
        ))}
      </div>
    </Section>
  );
}

function WhoItsFor() {
  const groups = [
    {
      title: "Shops and market traders",
      text: "Take payments at the counter or the stall without handling change.",
      photo: "Shop owner at a counter in Kampala, landscape 3:2",
    },
    {
      title: "Online sellers",
      text: "Send a payment link with every order on WhatsApp or Instagram.",
      photo: "Online seller packing orders, landscape 3:2",
    },
    {
      title: "Schools and clinics",
      text: "Collect fees with invoices that parents and patients pay by phone.",
      photo: "School bursar's office or clinic reception, landscape 3:2",
    },
    {
      title: "Service businesses",
      text: "Salons, boda operators and repair shops get paid on the spot.",
      photo: "Salon or boda rider at work, landscape 3:2",
    },
  ];
  return (
    <Section id="who" title="Who it's for">
      <ul className="grid gap-8 sm:grid-cols-2 lg:grid-cols-4">
        {groups.map((g) => (
          <li key={g.title} className="grid content-start gap-3">
            <ImagePlaceholder label={g.photo} />
            <h3 className="text-heading">{g.title}</h3>
            <p className="text-body text-muted-foreground">{g.text}</p>
          </li>
        ))}
      </ul>
    </Section>
  );
}

function ForDevelopers() {
  return (
    <Section id="developers" title="Building an app? Accept MTN and Airtel with one API.">
      <div className="grid items-start gap-10 lg:grid-cols-2">
        <CodePanel
          title="Check your test key"
          method="GET"
        >{`$ curl https://api.kivanta.example/v1/credentials/introspect \\
    -H "Authorization: Bearer $KIVANTA_SECRET_KEY"

{
  "data": {
    "project_id": "0193…",
    "environment": "sandbox",
    "scopes": []
  }
}`}</CodePanel>
        <div className="grid gap-6">
          <ul className="grid gap-4 text-body">
            <li>
              <span className="font-medium">Test keys from day one.</span>{" "}
              <span className="text-muted-foreground">
                Build against a sandbox with separate test and live credentials.
              </span>
            </li>
            <li>
              <span className="font-medium">Signed webhooks.</span>{" "}
              <span className="text-muted-foreground">
                Every payment event is signed so your server can trust it.
              </span>
            </li>
            <li>
              <span className="font-medium">OpenAPI.</span>{" "}
              <span className="text-muted-foreground">
                A complete specification and typed client.
              </span>
            </li>
          </ul>
          <div>
            <CtaLink href="/developers" variant="outline">
              Read the developer docs
            </CtaLink>
          </div>
        </div>
      </div>
    </Section>
  );
}

function Trust() {
  // ⚠️ Check this wording against the final settlement arrangement and legal advice before launch.
  return (
    <Section id="trust" title="Your money, your records">
      <div className="grid gap-8 md:grid-cols-2">
        <p className="text-body">Payments go to your business, not through a Kivanta wallet.</p>
        <p className="text-body">Every payment has a record you can check.</p>
      </div>
    </Section>
  );
}

function Faq() {
  const items = [
    {
      q: "Do I need a developer?",
      a: "No. You can create payment links, QR codes and invoices from your dashboard. If you have an app, a developer can use our API instead.",
    },
    {
      q: "How do I receive the money?",
      a: "Customers pay with MTN Mobile Money or Airtel Money, and payments go to your business. Kivanta doesn't keep your money in a wallet. We'll confirm the settlement details for your account before you go live.",
    },
    {
      q: "What does it cost?",
      a: "Prices will be published before launch. Creating an account and setting up your business is free.",
    },
    {
      q: "Which networks work?",
      a: "MTN Mobile Money and Airtel Money in Uganda. Both are being connected now, and more networks and countries will follow.",
    },
    {
      q: "When can I start?",
      a: "You can create your account and set up your business today. Receiving payments opens once the mobile money connections are certified. We'll let you know as soon as it's ready.",
    },
  ];
  return (
    <Section id="faq" title="Questions">
      <Accordion className="max-w-prose">
        {items.map((item) => (
          <AccordionItem key={item.q} value={item.q}>
            <AccordionTrigger className="text-body">{item.q}</AccordionTrigger>
            <AccordionContent className="text-body text-muted-foreground">
              {item.a}
            </AccordionContent>
          </AccordionItem>
        ))}
      </Accordion>
    </Section>
  );
}

function FinalCta() {
  return (
    <section className="mx-auto max-w-6xl px-6 pb-20 lg:px-8">
      <div className="grid gap-6 rounded-2xl border border-border bg-card p-8 md:flex md:items-center md:justify-between md:p-12">
        <div>
          <h2 className="text-title">Start getting paid by mobile money</h2>
          <EarlyAccessNote className="mt-2" />
        </div>
        <CtaLink href="/auth/register">Get early access</CtaLink>
      </div>
    </section>
  );
}
