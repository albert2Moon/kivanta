import { createKivantaClient, type Schemas } from "@kivanta/api-client";
import { Amount } from "@/components/kivanta/transaction-status-badge";
import { ClosingCta, CtaLink, PageHero, Prose, Section } from "@/components/marketing/blocks";
import { Phone } from "@/components/marketing/phone";
import { PayoutScreen, payoutSummary } from "@/components/marketing/phone-screens";
import { PlanTabs } from "@/components/marketing/plan-tabs";
import { featureLabel, feePercent, limitLabel, limitValue } from "@/features/billing/plan-labels";
import { env } from "@/lib/env";
import { pageMetadata } from "@/lib/metadata";
import { holdLine } from "@/lib/site";

export const metadata = pageMetadata({
  title: "Pricing",
  description:
    "Start free and pay a small fee on each mobile money payment you receive. Payouts to MTN Mobile Money or Airtel Money.",
  path: "/pricing",
});
// Prices come from the API's plan configuration; refresh hourly.
export const revalidate = 3600;

type Pricing = Schemas["PublicPricing"];
type Plan = Schemas["PlanConfig"];

/** The limits shown on each plan, in this order. */
const SHOWN_LIMITS = [
  "branches",
  "team_members",
  "included_sms_credits_per_month",
  "active_payment_links",
  "invoices_per_month",
  "report_history_days",
  "csv_export_days",
];
/** Limits that only matter to developers, behind a disclosure. */
const API_LIMITS = [
  "projects",
  "webhook_endpoints",
  "request_log_retention_days",
  "api_rate_per_minute",
];

/** The example sale used to explain the fee. */
const EXAMPLE_SALE_MINOR = 45_000;

async function loadPricing(): Promise<Pricing | null> {
  try {
    const api = createKivantaClient({
      baseUrl: env.KIVANTA_API_URL,
      fetch: (request) => fetch(request, { next: { revalidate } }),
    });
    const { data } = await api.GET("/v1/public/pricing");
    return data?.data ?? null;
  } catch {
    return null;
  }
}

export default async function PricingPage() {
  const pricing = await loadPricing();
  return (
    <>
      <PageHero
        title="Simple plans, a small fee per payment"
        description="Start free and pay only a fee on the payments you receive. Upgrade for a lower fee, more branches and team members, and extra business tools."
      >
        <CtaLink href="/auth/register">Get early access</CtaLink>
      </PageHero>
      {pricing ? <Plans pricing={pricing} /> : <Unavailable />}
      <ClosingCta />
    </>
  );
}

function Unavailable() {
  return (
    <Prose>
      <p>
        Prices can&apos;t be shown right now. Please try again in a few minutes, or contact us for
        details.
      </p>
    </Prose>
  );
}

function Plans({ pricing }: { pricing: Pricing }) {
  const selfServe = pricing.plans.filter((p) => !p.staff_only);
  const custom = pricing.plans.filter((p) => p.staff_only);
  const byCode = (code: string) => pricing.plans.find((p) => p.code === code)?.name ?? code;
  const entry = selfServe[0];
  const minPayoutFee = Math.min(...pricing.payout_fee_bands.map((b) => b.fee_minor));
  return (
    <>
      <Section
        title="Plans"
        description="Billed per calendar month, paid with MTN Mobile Money or Airtel Money. Upgrades start once you pay for the rest of the month; downgrades apply from the 1st of the next month and nothing is deleted."
      >
        <PlanTabs names={selfServe.map((p) => p.name)}>
          {selfServe.map((plan) => (
            <PlanColumn key={plan.code} plan={plan} />
          ))}
        </PlanTabs>
        {entry ? (
          <p className="mt-10 max-w-prose text-body text-muted-foreground">
            On a <Amount value={EXAMPLE_SALE_MINOR} /> sale on {entry.name}, the Kivanta fee is{" "}
            <Amount
              value={Math.round((EXAMPLE_SALE_MINOR * (entry.collection_fee_bps ?? 0)) / 10_000)}
            />{" "}
            ({feePercent(entry.collection_fee_bps)}). Payouts cost from{" "}
            {Number.isFinite(minPayoutFee) ? <Amount value={minPayoutFee} /> : null} each, plus the
            network&apos;s transfer fee.
          </p>
        ) : null}
        {custom.map((plan) => (
          <div key={plan.code} className="mt-12 border-t border-border pt-6">
            <h3 className="text-heading">{plan.name}</h3>
            <p className="mt-1.5 max-w-prose text-body text-muted-foreground">
              {plan.description}
              {plan.base_plan ? ` Starts from everything in ${byCode(plan.base_plan)}.` : ""}
            </p>
            <div className="mt-4">
              <CtaLink href="/contact" variant="outline">
                Talk to us
              </CtaLink>
            </div>
          </div>
        ))}
      </Section>
      <Section
        title="Payouts"
        description="Money you receive is held briefly, then paid to your MTN Mobile Money or Airtel Money number."
      >
        <div className="grid items-start gap-10 md:grid-cols-[1fr_1fr_auto]">
          <div>
            <h3 className="text-heading">Payout fee</h3>
            <table className="mt-3 w-full text-ui">
              <tbody>
                {pricing.payout_fee_bands.map((band, i) => {
                  const from =
                    i === 0 ? 0 : (pricing.payout_fee_bands[i - 1]?.up_to_minor ?? 0) + 1;
                  return (
                    <tr key={i} className="border-t border-border">
                      <td className="py-2 text-muted-foreground">
                        {band.up_to_minor == null ? (
                          <>
                            Over <Amount value={from - 1} />
                          </>
                        ) : (
                          <>
                            <Amount value={from} /> – <Amount value={band.up_to_minor} />
                          </>
                        )}
                      </td>
                      <td className="py-2 text-right">
                        <Amount value={band.fee_minor} />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
            <p className="mt-3 text-ui text-muted-foreground">
              Plus the network&apos;s own transfer fee. The automatic daily payout is free on{" "}
              {selfServe
                .filter((p) => p.features?.includes("free_daily_payout"))
                .map((p) => p.name)
                .join(" and ") || "paid plans"}
              .
            </p>
          </div>
          <div>
            <h3 className="text-heading">Holding period</h3>
            <p className="mt-3 text-body text-muted-foreground">
              New payments can be paid out after {pricing.hold_hours_default} hours. Once your
              business is established with Kivanta this drops to {pricing.hold_hours_established}{" "}
              hours, on every plan.
            </p>
            <p className="mt-3 text-body text-muted-foreground">{holdLine}</p>
          </div>
          <Phone crop="top" size="sm" summary={payoutSummary} className="mx-auto">
            <PayoutScreen />
          </Phone>
        </div>
      </Section>
      {pricing.addons.length > 0 ? (
        <Section title="Add-ons" description="Extra capacity without changing plan.">
          <ul className="grid gap-x-10 gap-y-6 sm:grid-cols-2">
            {pricing.addons.map((a) => (
              <li key={a.code} className="border-t border-border pt-5">
                <h3 className="text-heading">{a.name}</h3>
                <p className="mt-1.5 text-body text-muted-foreground">
                  <Amount value={a.monthly_amount_minor} /> a month.{" "}
                  {Object.entries(a.raises)
                    .map(([k, n]) => `Adds ${n} to ${limitLabel(k).toLowerCase()}`)
                    .join(", ")}
                  . On {a.plans.map(byCode).join(", ")}.
                </p>
              </li>
            ))}
          </ul>
        </Section>
      ) : null}
      <Section title="Always included" description="Never limited by plan.">
        <ul className="grid list-disc gap-1.5 pl-5 text-body text-muted-foreground">
          <li>Receiving payments, refunds and your balance</li>
          <li>Customers, receipts and Kivanta&apos;s SMS and email templates</li>
          <li>Test mode for building and trying everything first</li>
          <li>SMS and email bundles, bought separately whenever you need them</li>
        </ul>
      </Section>
    </>
  );
}

function PlanColumn({ plan }: { plan: Plan }) {
  const limits = plan.limits ?? {};
  const monthly = plan.monthly_amount_minor ?? 0;
  const annual = plan.annual_amount_minor;
  const freeMonths = annual && monthly ? Math.round(12 - annual / monthly) : 0;
  const smsCredits = Number(limits["included_sms_credits_per_month"] ?? 0);
  const freePayout = (plan.features ?? []).includes("free_daily_payout");
  return (
    <div className="flex flex-1 flex-col border-t border-border pt-5">
      <h3 className="text-heading">{plan.name}</h3>
      <p className="mt-1.5 text-body text-muted-foreground">{plan.description}</p>
      <div className="mt-5">
        <Amount value={monthly} size="heading" />
        <span className="text-ui text-muted-foreground"> a month</span>
      </div>
      {annual ? (
        <p className="mt-1 text-caption text-muted-foreground">
          Or <Amount value={annual} /> a year
          {freeMonths > 0 ? ` (${freeMonths} month${freeMonths === 1 ? "" : "s"} free)` : ""}
        </p>
      ) : null}
      <p className="mt-3 text-ui">
        <strong>{feePercent(plan.collection_fee_bps)}</strong>{" "}
        <span className="text-muted-foreground">per payment received</span>
      </p>
      <ul className="mt-5 grid gap-1.5 text-ui">
        {SHOWN_LIMITS.filter((k) => k in limits).map((k) => (
          <li key={k} className="flex justify-between gap-4 border-t border-border pt-1.5">
            <span className="text-muted-foreground">{limitLabel(k)}</span>
            <span className="tabular-nums">{limitValue(limits[k])}</span>
          </li>
        ))}
        <li className="flex justify-between gap-4 border-t border-border pt-1.5">
          <span className="text-muted-foreground">Daily payout</span>
          <span>{freePayout ? "Free" : "Payout fee applies"}</span>
        </li>
      </ul>
      {smsCredits === 0 ? (
        <p className="mt-3 text-caption text-muted-foreground">
          SMS confirmations use SMS credits.
        </p>
      ) : null}
      {API_LIMITS.some((k) => k in limits) ? (
        <details className="mt-4 text-ui">
          <summary className="flex min-h-11 cursor-pointer items-center font-medium outline-none focus-visible:ring-3 focus-visible:ring-ring">
            API limits
          </summary>
          <ul className="grid gap-1.5">
            {API_LIMITS.filter((k) => k in limits).map((k) => (
              <li key={k} className="flex justify-between gap-4 border-t border-border pt-1.5">
                <span className="text-muted-foreground">{limitLabel(k)}</span>
                <span className="tabular-nums">{limitValue(limits[k])}</span>
              </li>
            ))}
          </ul>
        </details>
      ) : null}
      {(plan.features ?? []).length > 0 ? (
        <ul className="mt-4 grid gap-1 text-ui">
          {(plan.features ?? []).map((f) => (
            <li key={f}>✓ {featureLabel(f)}</li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
