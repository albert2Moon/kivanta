import { Card } from "@kivanta/ui";
import {
  BadgeCheck,
  Bell,
  Building2,
  Code2,
  FileText,
  Fingerprint,
  KeyRound,
  Layers,
  Link2,
  Mail,
  MessageSquare,
  QrCode,
  RefreshCw,
  Repeat,
  ScrollText,
  ShieldCheck,
  Smartphone,
  Webhook,
} from "lucide-react";

import { AvailabilityBadge, CtaLink, FeatureGrid, Section } from "@/components/marketing/blocks";

export default function HomePage() {
  return (
    <>
      <Hero />
      <PaymentMethods />
      <Section
        id="infrastructure"
        title="Built around verified outcomes, not optimistic responses"
        description="Mobile money is asynchronous. Kivanta's payment engine is designed so a payment is only ever recorded as successful after the provider confirms it and Kivanta verifies that confirmation."
      >
        <FlowDiagram />
        <div className="mt-10">
          <FeatureGrid
            features={[
              {
                icon: Repeat,
                title: "Idempotent requests",
                description:
                  "Every collection request carries an idempotency key, so network retries never charge a customer twice.",
                status: "planned",
              },
              {
                icon: BadgeCheck,
                title: "Verified confirmation",
                description:
                  "Callbacks are verified and confirmed with a provider status query before a payment is marked successful.",
                status: "planned",
              },
              {
                icon: RefreshCw,
                title: "Reconciliation",
                description:
                  "Scheduled reconciliation detects late confirmations and mismatches between Kivanta and providers.",
                status: "planned",
              },
            ]}
          />
        </div>
      </Section>
      <Section
        id="developers"
        title="One integration, many projects"
        description="A developer organization can run several projects — each with its own sandbox and live credentials, webhooks, usage and transactions."
      >
        <FeatureGrid
          features={[
            {
              icon: Layers,
              title: "Projects and environments",
              description:
                "Separate sandbox and live environments per project, isolated from each other.",
              status: "early-access",
            },
            {
              icon: KeyRound,
              title: "Secret API keys",
              description:
                "Keys are shown once and stored only as hashes. Live keys require a verified organization.",
              status: "early-access",
            },
            {
              icon: Code2,
              title: "OpenAPI specification",
              description:
                "A machine-readable spec and typed client generated from the API itself.",
              status: "early-access",
            },
            {
              icon: Webhook,
              title: "Signed webhooks",
              description:
                "HMAC-SHA256 signed events with timestamps to prevent replay, retried with backoff.",
              status: "planned",
            },
            {
              icon: Smartphone,
              title: "Collections API",
              description:
                "Request payments from MTN MoMo and Airtel Money wallets with one normalised API.",
              status: "planned",
            },
            {
              icon: ScrollText,
              title: "Request logs",
              description: "Inspect every API call made with your keys, with secrets redacted.",
              status: "planned",
            },
          ]}
        />
      </Section>
      <Section
        id="businesses"
        title="Get paid without writing code"
        description="Businesses will be able to accept mobile money through links, QR codes, invoices and hosted checkout — straight from the dashboard."
      >
        <FeatureGrid
          columns={2}
          features={[
            {
              icon: Link2,
              title: "Payment links",
              description: "Share a link by WhatsApp, SMS or email and get paid by mobile money.",
              status: "planned",
            },
            {
              icon: QrCode,
              title: "QR payments",
              description: "Printable QR codes for counters, branches and deliveries.",
              status: "planned",
            },
            {
              icon: FileText,
              title: "Invoices",
              description: "Professional invoices with a pay-by-link on every one.",
              status: "planned",
            },
            {
              icon: Building2,
              title: "Teams and branches",
              description: "Invite staff with roles that limit what each person can see and do.",
              status: "early-access",
            },
          ]}
        />
      </Section>
      <Section
        id="communication"
        title="Email and SMS on the same platform"
        description="Send transaction receipts, reminders and your own messages. Credits are owned by your organization and can be allocated across projects."
      >
        <FeatureGrid
          features={[
            {
              icon: Mail,
              title: "Email notifications",
              description: "Transactional email through a single API, with delivery tracking.",
              status: "planned",
            },
            {
              icon: MessageSquare,
              title: "SMS notifications",
              description: "SMS to customers across supported networks, billed per segment.",
              status: "planned",
            },
            {
              icon: Bell,
              title: "Payment-triggered messages",
              description:
                "Automatic receipts — delivered independently, so a messaging delay never blocks a payment.",
              status: "planned",
            },
          ]}
        />
      </Section>
      <Security />
      <Section
        id="pricing"
        title="Transparent pricing, published before launch"
        description="Pricing for payments, subscriptions and email/SMS credits will be published before general availability. Early-access organizations can build in sandbox at no cost."
      >
        <CtaLink href="/pricing" variant="outline">
          How pricing will work
        </CtaLink>
      </Section>
      <CtaBand />
    </>
  );
}

function Hero() {
  return (
    <div className="mx-auto grid max-w-6xl items-center gap-12 px-6 pt-16 pb-20 sm:pt-24 lg:grid-cols-[1.1fr_1fr] lg:px-8">
      <div>
        <p className="text-ui text-muted-foreground">Pre-launch, early access</p>
        <h1 className="mt-3 max-w-prose text-display">
          Accept MTN and Airtel mobile money with one integration.
        </h1>
        <p className="mt-5 max-w-prose text-body text-muted-foreground">
          Kivanta is payment and business communication infrastructure: collections, payment links,
          invoices, and email and SMS to your customers. Starting in Uganda, built for Africa.
        </p>
        <div className="mt-8 flex flex-wrap gap-3">
          <CtaLink href="/auth/register">Start building</CtaLink>
          <CtaLink href="/businesses" variant="outline">
            Kivanta for businesses
          </CtaLink>
        </div>
      </div>
      <CodeSample />
    </div>
  );
}

/** A real product fragment: this endpoint exists today. Code blocks use the dark graphite surface. */
function CodeSample() {
  return (
    <div>
      <div className="flex items-center justify-between gap-3 pb-3">
        <span className="text-ui font-medium">Verify your test key</span>
        <span className="rounded-md bg-muted px-2 py-0.5 font-mono text-code text-muted-foreground">
          GET
        </span>
      </div>
      <pre className="overflow-x-auto rounded-lg bg-graphite-900 p-5 font-mono text-code text-graphite-100">
        <code>{`$ curl https://api.kivanta.example/v1/credentials/introspect \\
    -H "Authorization: Bearer $KIVANTA_SECRET_KEY"

{
  "data": {
    "project_id": "0193…",
    "environment": "sandbox",
    "scopes": []
  }
}`}</code>
      </pre>
      <p className="mt-3 text-caption text-muted-foreground">
        The hostname is illustrative. Payment endpoints are published once provider integrations are
        certified.
      </p>
    </div>
  );
}

function PaymentMethods() {
  const methods = [
    { name: "MTN Mobile Money", market: "Uganda" },
    { name: "Airtel Money", market: "Uganda" },
  ];
  return (
    <Section
      id="payment-methods"
      title="Mobile money first"
      description="Integrations are in development and are not yet live. Going live depends on provider agreements and certification — we will announce each one when it is actually available."
    >
      <ul className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {methods.map((m) => (
          <li key={m.name}>
            <Card className="flex items-center justify-between gap-4 p-5">
              <div>
                <p className="text-ui font-medium">{m.name}</p>
                <p className="text-caption text-muted-foreground">{m.market}</p>
              </div>
              <AvailabilityBadge status="planned" />
            </Card>
          </li>
        ))}
        <li>
          <Card className="flex h-full items-center p-5 text-ui text-muted-foreground">
            More providers and markets will follow, through the same adapter interface.
          </Card>
        </li>
      </ul>
    </Section>
  );
}

function FlowDiagram() {
  const steps = [
    { label: "Your app or dashboard", detail: "Request with idempotency key" },
    { label: "Kivanta API", detail: "Validate, authorise, record" },
    { label: "Provider router", detail: "Select MTN or Airtel adapter" },
    { label: "Provider", detail: "Customer approves on phone" },
    { label: "Verified result", detail: "Callback + status query" },
    { label: "Your webhook", detail: "Signed event delivered" },
  ];
  return (
    <ol className="grid gap-3 sm:grid-cols-2 lg:grid-cols-6" aria-label="Payment flow">
      {steps.map((s, i) => (
        <li key={s.label} className="rounded-xl border border-border bg-card p-4">
          <span className="amount text-caption text-muted-foreground">{i + 1}</span>
          <p className="mt-2 text-ui font-medium">{s.label}</p>
          <p className="mt-1 text-caption text-muted-foreground">{s.detail}</p>
        </li>
      ))}
    </ol>
  );
}

function Security() {
  const points = [
    {
      icon: ShieldCheck,
      title: "Tenant isolation",
      text: "Every request is authorised against organization membership on the server. Projects and credentials are bound to their organization by database constraints.",
    },
    {
      icon: Fingerprint,
      title: "Secrets handled carefully",
      text: "Passwords use Argon2id. Session tokens and API keys are stored only as hashes and shown once.",
    },
    {
      icon: ScrollText,
      title: "Audit trail",
      text: "Security-relevant actions are written to an append-only audit log in the same transaction as the change.",
    },
    {
      icon: Building2,
      title: "Not a custodian",
      text: "Kivanta is payment infrastructure. It does not hold customer funds or operate wallets.",
    },
  ];
  return (
    <Section
      id="security"
      title="Engineered like financial infrastructure from day one"
      description="These are properties of the platform as it is built today — not certifications. We will publish compliance status only when it is real."
    >
      <ul className="grid gap-8 sm:grid-cols-2">
        {points.map((p) => {
          const Icon = p.icon;
          return (
            <li key={p.title} className="flex gap-4">
              <Icon className="mt-0.5 size-5 shrink-0 text-muted-foreground" aria-hidden />
              <div>
                <h3 className="text-heading">{p.title}</h3>
                <p className="mt-1 text-body text-muted-foreground">{p.text}</p>
              </div>
            </li>
          );
        })}
      </ul>
    </Section>
  );
}

function CtaBand() {
  return (
    <section className="mx-auto max-w-6xl px-6 pb-20 lg:px-8">
      <div className="grid gap-10 rounded-2xl border border-border bg-card p-8 md:grid-cols-2 md:gap-12 md:p-12">
        <div>
          <h2 className="text-heading">Integrate Kivanta</h2>
          <p className="mt-2 text-body text-muted-foreground">
            Create a developer organization, set up projects and sandbox keys, and follow the API as
            it grows.
          </p>
          <div className="mt-5">
            <CtaLink href="/auth/register">Create a developer account</CtaLink>
          </div>
        </div>
        <div>
          <h2 className="text-heading">Register your business</h2>
          <p className="mt-2 text-body text-muted-foreground">
            Set up your business profile and team now; payment tools will appear in your dashboard
            as they launch.
          </p>
          <div className="mt-5">
            <CtaLink href="/auth/register" variant="outline">
              Register a business
            </CtaLink>
          </div>
        </div>
      </div>
    </section>
  );
}
