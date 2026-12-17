import { CheckCircle2, Info, Receipt } from "lucide-react";
import type { Metadata } from "next";
import { notFound } from "next/navigation";

import { TimeSeriesChart } from "@/components/charts/time-series-chart";
import {
  CheckoutFailed,
  CheckoutPay,
  CheckoutSuccess,
  CheckoutWaiting,
} from "@/components/checkout/checkout";
import { KpiPending, KpiRow } from "@/components/kivanta/kpi-row";
import { StatusText } from "@/components/kivanta/status-text";
import { TestBand, TestDataLabel } from "@/components/kivanta/test-mode";
import {
  Amount,
  TransactionStatusBadge,
  type TransactionStatus,
} from "@/components/kivanta/transaction-status-badge";
import { ThemeToggle } from "@/components/layout/theme-toggle";
import { CodePanel } from "@/components/marketing/blocks";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
  Item,
  ItemActions,
  ItemContent,
  ItemGroup,
  ItemMedia,
  ItemTitle,
} from "@/components/ui/item";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";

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
  { className: "text-display", label: "text-display, 36/40" },
  { className: "text-title", label: "text-title, 24/32" },
  { className: "text-heading", label: "text-heading, 18/26" },
  { className: "text-body", label: "text-body, 16/26" },
  { className: "text-ui", label: "text-ui, 14/20" },
  { className: "text-caption", label: "text-caption, 12/16" },
  { className: "font-mono text-code", label: "text-code, 13/20 (Roboto Mono)" },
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

const chartSpecimen = ["11 Dec", "12 Dec", "13 Dec", "14 Dec", "15 Dec", "16 Dec", "17 Dec"].map(
  (date, i) => ({
    date,
    value: [820000, 940000, 760000, 1100000, 1250000, 980000, 1320000][i]!,
    previous: [700000, 760000, 810000, 690000, 900000, 870000, 1010000][i]!,
  }),
);

const merchant = { name: "Mama Nalongo's Shop", location: "Kisenyi, Kampala", verified: true };

function Specimen({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="grid min-w-0 gap-4">
      <h2 className="text-heading">{title}</h2>
      {children}
    </section>
  );
}

export default function DesignPage() {
  if (process.env.NODE_ENV === "production") notFound();
  return (
    <div className="min-h-dvh">
      <TestBand />
      <main className="grid max-w-[1400px] gap-12 px-6 py-10 lg:px-8 [&>*]:min-w-0">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <h1 className="text-title">Design system</h1>
            <TestDataLabel />
          </div>
          <ThemeToggle />
        </div>
        <Alert>
          <Info />
          <AlertTitle>Development only</AlertTitle>
          <AlertDescription>
            Specimens for checking tokens and shadcn components in light and dark mode. Values are
            examples, not platform data.
          </AlertDescription>
        </Alert>

        <Specimen title="Colour tokens">
          <ul className="grid grid-cols-2 gap-4 sm:grid-cols-4 lg:grid-cols-6">
            {colours.map((c) => (
              <li key={c.name} className="grid gap-2">
                <span className={`h-12 rounded-md border border-border ${c.className}`} />
                <span className="text-caption text-muted-foreground">{c.name}</span>
              </li>
            ))}
          </ul>
        </Specimen>

        <Specimen title="Type scale">
          <ul className="grid gap-3">
            {typeScale.map((t) => (
              <li key={t.label} className="flex flex-wrap items-baseline gap-4">
                <span className={t.className}>Payments you receive</span>
                <span className="text-caption text-muted-foreground">{t.label}</span>
              </li>
            ))}
          </ul>
        </Specimen>

        <Specimen title="Buttons, badges and status">
          <div className="flex flex-wrap gap-3">
            <Button>Create payment link</Button>
            <Button variant="outline">Copy key</Button>
            <Button variant="secondary">Export</Button>
            <Button variant="ghost">Cancel</Button>
            <Button variant="destructive">Revoke key</Button>
            <Button disabled>Disabled</Button>
          </div>
          <div className="flex flex-wrap items-center gap-3">
            <Badge variant="outline">Sandbox only</Badge>
            <Badge variant="destructive">Verification rejected</Badge>
            <TestDataLabel />
            <StatusText tone="on">Active</StatusText>
            <StatusText tone="off">Revoked</StatusText>
            <StatusText tone="blocked">Suspended</StatusText>
          </div>
        </Specimen>

        <Specimen title="Form controls">
          <FieldGroup className="max-w-md">
            <Field>
              <FieldLabel htmlFor="d-phone">Phone number</FieldLabel>
              <Input id="d-phone" placeholder="+256 772 418 093" />
              <FieldDescription>Formatted as +256 772 418 093.</FieldDescription>
            </Field>
            <Field data-invalid>
              <FieldLabel htmlFor="d-name">Business name</FieldLabel>
              <Input id="d-name" aria-invalid />
              <FieldError>Enter your business name.</FieldError>
            </Field>
          </FieldGroup>
        </Specimen>

        <Specimen title="Amounts and KPIs">
          <div className="grid gap-3">
            <Amount value={1250000} size="display" />
            <Amount value={1250000} size="heading" />
            <Amount value={1250000} />
            <Amount value={1250000} compact />
            <Amount value={60000} reversed />
          </div>
          <KpiRow
            items={[
              {
                label: "Collected today",
                value: <Amount value={4325000} size="display" compact />,
              },
              { label: "Success rate", value: "96.4%" },
              { label: "Awaiting approval", value: 12 },
            ]}
          />
          <KpiPending>Payment figures appear once collections are live.</KpiPending>
        </Specimen>

        <Specimen title="Transaction statuses (comfortable rows)">
          <div className="overflow-hidden rounded-xl border border-border bg-card">
            <Table>
              <TableHeader className="bg-muted/50">
                <TableRow>
                  <TableHead className="px-4 text-caption font-medium text-muted-foreground">
                    Status
                  </TableHead>
                  <TableHead className="px-4 text-caption font-medium text-muted-foreground">
                    Payer
                  </TableHead>
                  <TableHead className="px-4 text-right text-caption font-medium text-muted-foreground">
                    Amount
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {statuses.map((s) => (
                  <TableRow key={s.status} className="h-13">
                    <TableCell className="px-4">
                      <TransactionStatusBadge status={s.status} />
                    </TableCell>
                    <TableCell className="amount px-4">{s.payer}</TableCell>
                    <TableCell className="px-4 text-right">
                      <Amount value={s.amount} reversed={s.status === "reversed"} />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        </Specimen>

        <Specimen title="Chart">
          <Card>
            <CardHeader>
              <CardTitle>Payments received</CardTitle>
              <CardDescription>
                This week in chart-1, last week in chart-2. Specimen values.
              </CardDescription>
            </CardHeader>
            <CardContent>
              <TimeSeriesChart
                data={chartSpecimen}
                label="This week"
                previousLabel="Last week"
                emptyTitle="No payments yet"
              />
            </CardContent>
          </Card>
        </Specimen>

        <Specimen title="Empty state and items">
          <Empty className="border border-border">
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <Receipt />
              </EmptyMedia>
              <EmptyTitle>No payments yet</EmptyTitle>
              <EmptyDescription>Create a payment link to start collecting.</EmptyDescription>
            </EmptyHeader>
            <EmptyContent>
              <Button>Create payment link</Button>
            </EmptyContent>
          </Empty>
          <ItemGroup className="max-w-xl">
            <Item variant="outline" size="sm">
              <ItemMedia>
                <CheckCircle2 className="size-5 text-success" aria-hidden />
              </ItemMedia>
              <ItemContent>
                <ItemTitle className="font-normal text-muted-foreground">
                  Create a project
                </ItemTitle>
              </ItemContent>
            </Item>
            <Item variant="outline" size="sm">
              <ItemContent>
                <ItemTitle>Create a test key</ItemTitle>
              </ItemContent>
              <ItemActions>
                <Button size="sm">Create key</Button>
              </ItemActions>
            </Item>
          </ItemGroup>
        </Specimen>

        <Specimen title="Hosted checkout (420px column)">
          <p className="text-ui text-muted-foreground">
            Not live until collections exist. Logo tiles are slots for the licensed MTN and Airtel
            logos.
          </p>
          <div className="flex gap-6 overflow-x-auto pb-2">
            {[
              <CheckoutPay
                key="pay"
                merchant={merchant}
                amount={45000}
                description="School shoes, size 34"
                phone="772 418 093"
                network="mtn"
              />,
              <CheckoutWaiting
                key="wait"
                merchant={merchant}
                amount={45000}
                phone="+256 772 418 093"
                network="mtn"
                expiresIn="2:41"
              />,
              <CheckoutSuccess
                key="ok"
                merchant={merchant}
                amount={45000}
                description="School shoes, size 34"
                phone="+256 772 418 093"
                network="mtn"
                paidAt="17 Dec 2026, 13:21"
                reference="KV-48213"
              />,
              <CheckoutFailed key="fail" merchant={merchant} amount={45000} network="mtn" />,
            ].map((screen) => (
              <div
                key={screen.key}
                className="h-[820px] w-[390px] shrink-0 overflow-hidden rounded-xl border border-border"
              >
                {screen}
              </div>
            ))}
          </div>
        </Specimen>

        <Specimen title="Code">
          <CodePanel
            title="Check your test key"
            method="GET"
          >{`curl https://api.kivanta.example/v1/credentials/introspect -H "Authorization: Bearer kv_test_…"`}</CodePanel>
        </Specimen>
      </main>
    </div>
  );
}
