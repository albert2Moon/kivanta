import {
  Badge,
  Button,
  Callout,
  Card,
  CardBody,
  CardHeader,
  EmptyState,
  Field,
  Input,
  Select,
  StatRow,
  TBody,
  TD,
  TH,
  THead,
  TR,
  Table,
  TestBand,
  TestDataLabel,
} from "@kivanta/ui";
import { Info, Receipt } from "lucide-react";
import type { Metadata } from "next";
import { notFound } from "next/navigation";

import {
  Amount,
  TransactionStatusBadge,
  type TransactionStatus,
} from "@/components/kivanta/transaction-status-badge";
import { ThemeToggle } from "@/components/layout/theme-toggle";

export const metadata: Metadata = { title: "Design system", robots: { index: false } };

/**
 * Development-only reference for docs/design/kivanta-design-system.md.
 * Every figure below is a component specimen, not platform data.
 */
const colours = [
  { name: "primary (Nile)", className: "bg-primary" },
  { name: "foreground (Graphite)", className: "bg-foreground" },
  { name: "background (Mist)", className: "bg-background" },
  { name: "card (Paper)", className: "bg-card" },
  { name: "muted", className: "bg-muted" },
  { name: "border", className: "bg-border" },
  { name: "success", className: "bg-success" },
  { name: "destructive", className: "bg-destructive" },
  { name: "test (Gold)", className: "bg-test" },
  { name: "chart-1", className: "bg-chart-1" },
  { name: "chart-2", className: "bg-chart-2" },
  { name: "sidebar", className: "bg-sidebar" },
];

const typeScale = [
  { className: "text-display", label: "text-display · 36/40" },
  { className: "text-title", label: "text-title · 24/32" },
  { className: "text-heading", label: "text-heading · 18/26" },
  { className: "text-body", label: "text-body · 16/26" },
  { className: "text-ui", label: "text-ui · 14/20" },
  { className: "text-caption", label: "text-caption · 12/16" },
  { className: "font-mono text-code", label: "text-code · 13/20 (Roboto Mono)" },
];

const statuses: { status: TransactionStatus; amount: number; payer: string }[] = [
  { status: "successful", amount: 45000, payer: "+256 772 418 093" },
  { status: "failed", amount: 12500, payer: "+256 701 220 415" },
  { status: "pending", amount: 250000, payer: "+256 782 330 118" },
  { status: "processing", amount: 8000, payer: "+256 752 904 661" },
  { status: "created", amount: 1250000, payer: "+256 776 512 300" },
  { status: "cancelled", amount: 30000, payer: "+256 744 100 220" },
  { status: "expired", amount: 5000, payer: "+256 789 006 541" },
  { status: "reversed", amount: 60000, payer: "+256 703 771 902" },
];

export default function DesignPage() {
  if (process.env.NODE_ENV === "production") notFound();
  return (
    <div className="min-h-dvh">
      <TestBand />
      <main className="mx-auto grid max-w-5xl gap-10 px-6 py-10 lg:px-8">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <h1 className="text-title">Design system</h1>
            <TestDataLabel />
          </div>
          <ThemeToggle />
        </div>
        <Callout icon={<Info />} title="Development only">
          Specimens for checking tokens and components in light and dark mode. The values below are
          examples, not platform data.
        </Callout>

        <section className="grid gap-4">
          <h2 className="text-heading">Colour tokens</h2>
          <ul className="grid grid-cols-2 gap-4 sm:grid-cols-4">
            {colours.map((c) => (
              <li key={c.name} className="grid gap-2">
                <span className={`h-12 rounded-md border border-border ${c.className}`} />
                <span className="text-caption text-muted-foreground">{c.name}</span>
              </li>
            ))}
          </ul>
        </section>

        <section className="grid gap-4">
          <h2 className="text-heading">Type scale</h2>
          <ul className="grid gap-3">
            {typeScale.map((t) => (
              <li key={t.label} className="flex flex-wrap items-baseline gap-4">
                <span className={t.className}>Collected today</span>
                <span className="text-caption text-muted-foreground">{t.label}</span>
              </li>
            ))}
          </ul>
        </section>

        <section className="grid gap-4">
          <h2 className="text-heading">Buttons and inputs</h2>
          <div className="flex flex-wrap gap-3">
            <Button>Create payment link</Button>
            <Button variant="outline">Copy key</Button>
            <Button variant="secondary">Export</Button>
            <Button variant="ghost">Cancel</Button>
            <Button variant="destructive">Revoke key</Button>
            <Button disabled>Disabled</Button>
          </div>
          <div className="grid max-w-md gap-4">
            <Field label="Phone number" htmlFor="d-phone" hint="Formatted as +256 772 418 093.">
              <Input id="d-phone" placeholder="+256 772 418 093" />
            </Field>
            <Field label="Network" htmlFor="d-net" error="Select a network.">
              <Select id="d-net" aria-invalid>
                <option>Select…</option>
              </Select>
            </Field>
          </div>
          <div className="flex flex-wrap gap-2">
            <Badge>Neutral tag</Badge>
            <Badge tone="destructive">Blocked</Badge>
            <TestDataLabel />
          </div>
        </section>

        <section className="grid gap-4">
          <h2 className="text-heading">Amounts</h2>
          <div className="grid gap-3">
            <Amount value={1250000} size="display" />
            <Amount value={1250000} size="heading" />
            <Amount value={1250000} />
            <Amount value={1250000} compact />
            <Amount value={60000} reversed />
          </div>
          <StatRow
            items={[
              {
                label: "Collected today",
                value: <Amount value={4325000} size="display" compact />,
              },
              { label: "Success rate", value: "96.4%" },
              { label: "Awaiting approval", value: 12 },
            ]}
          />
        </section>

        <section className="grid gap-4">
          <h2 className="text-heading">Transaction statuses</h2>
          <Card>
            <CardHeader
              title="Transactions"
              description="Comfortable density (business dashboard)."
            />
            <Table density="comfortable">
              <THead>
                <tr>
                  <TH>Status</TH>
                  <TH>Payer</TH>
                  <TH numeric>Amount</TH>
                </tr>
              </THead>
              <TBody>
                {statuses.map((s) => (
                  <TR key={s.status}>
                    <TD>
                      <TransactionStatusBadge status={s.status} />
                    </TD>
                    <TD className="amount">{s.payer}</TD>
                    <TD numeric>
                      <Amount value={s.amount} reversed={s.status === "reversed"} />
                    </TD>
                  </TR>
                ))}
              </TBody>
            </Table>
          </Card>
        </section>

        <section className="grid gap-4">
          <h2 className="text-heading">Empty state and code</h2>
          <Card>
            <CardBody>
              <EmptyState
                icon={<Receipt />}
                title="No payments yet"
                description="Create a payment link to start collecting."
              />
            </CardBody>
          </Card>
          <pre className="overflow-x-auto rounded-lg bg-graphite-900 p-5 font-mono text-code text-graphite-100">
            <code>{`curl https://api.kivanta.example/v1/credentials/introspect -H "Authorization: Bearer kv_test_…"`}</code>
          </pre>
        </section>
      </main>
    </div>
  );
}
