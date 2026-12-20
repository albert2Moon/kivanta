/** Labels for plan limits and features. The API decides them; these only name them. */

export const limitLabels: Record<string, string> = {
  branches: "Branches",
  team_members: "Team members",
  active_payment_links: "Active payment links",
  invoices_per_month: "Invoices a month",
  projects: "Projects",
  webhook_endpoints: "Webhook endpoints",
  request_log_retention_days: "Request log history (days)",
  report_history_days: "Report history (days)",
  csv_export_days: "CSV export range (days)",
  api_rate_per_minute: "API requests a minute",
  included_sms_credits_per_month: "Included SMS credits a month",
  free_payouts_on_request_per_day: "Free payouts on request a day",
};

export const featureLabels: Record<string, string> = {
  custom_message_templates: "Your own message templates",
  auto_invoice_reminders: "Automatic invoice reminders",
  payout_on_request: "Payouts on request",
  free_daily_payout: "Free daily payout",
};

export const limitLabel = (key: string) => limitLabels[key] ?? key;
export const featureLabel = (key: string) => featureLabels[key] ?? key;

/** 275 → "2.75%". */
export function feePercent(bps: number | null | undefined) {
  if (bps == null) return "—";
  return `${(bps / 100).toLocaleString("en-UG", { maximumFractionDigits: 2 })}%`;
}

/** A limit value for display: `null` is unlimited. */
export function limitValue(value: number | null | undefined) {
  return value == null ? "Unlimited" : value.toLocaleString("en-UG");
}
