const dateTime = new Intl.DateTimeFormat("en-GB", {
  day: "2-digit",
  month: "short",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  timeZone: "UTC",
});
const dateOnly = new Intl.DateTimeFormat("en-GB", {
  day: "2-digit",
  month: "short",
  year: "numeric",
  timeZone: "UTC",
});

/** Formats an ISO timestamp in UTC (the platform's canonical time zone). */
export function formatDateTime(iso: string | null | undefined): string {
  if (!iso) return "—";
  return `${dateTime.format(new Date(iso))} UTC`;
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return "—";
  return dateOnly.format(new Date(iso));
}

/** `org_owner` -> `Owner`, `platform_super_admin` -> `Super admin`. */
/** An email for display; closed accounts have a placeholder address, shown as a dash. */
export function displayEmail(email: string): string {
  return email.endsWith("@closed.kivanta.invalid") ? "—" : email;
}

export function roleLabel(role: string): string {
  const label = role.replace(/^(org|platform)_/, "").replace(/_/g, " ");
  return label.charAt(0).toUpperCase() + label.slice(1);
}

const kampalaTime = new Intl.DateTimeFormat("en-GB", {
  hour: "2-digit",
  minute: "2-digit",
  timeZone: "Africa/Kampala",
});
const kampalaDay = new Intl.DateTimeFormat("en-CA", { timeZone: "Africa/Kampala" });

/** "Today, 11:02", "Yesterday", "3 days ago" or a date, in Kampala time (for staff queues). */
export function formatRelativeDay(iso: string | null | undefined, now: Date = new Date()): string {
  if (!iso) return "—";
  const date = new Date(iso);
  const dayMs = 86_400_000;
  const days = Math.round(
    (Date.parse(kampalaDay.format(now)) - Date.parse(kampalaDay.format(date))) / dayMs,
  );
  if (days <= 0) return `Today, ${kampalaTime.format(date)}`;
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days} days ago`;
  return formatDate(iso);
}

const kampalaDateTime = new Intl.DateTimeFormat("en-GB", {
  day: "2-digit",
  month: "short",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  timeZone: "Africa/Kampala",
});

/** Date and time in Kampala (EAT), for Control screens that show "Updated … EAT". */
export function formatDateTimeEat(iso: string | null | undefined): string {
  if (!iso) return "—";
  return `${kampalaDateTime.format(new Date(iso))} EAT`;
}

const targetLabels: Record<string, string> = {
  api_credential: "API key",
  billing_invoice: "Kivanta invoice",
  branch: "Branch",
  case: "Case",
  credit_purchase: "Credit purchase",
  email_change: "Email change",
  invitation: "Invitation",
  invoice: "Invoice",
  message: "Message",
  message_template: "Message template",
  onboarding_record: "Onboarding",
  organization: "Organisation",
  outbox_event: "Background job",
  payment: "Payment",
  payment_link: "Payment link",
  payout: "Payout",
  payout_account: "Payout number",
  project: "Project",
  reconciliation_run: "Reconciliation",
  refund: "Refund",
  risk_flag: "Risk flag",
  session: "Session",
  staff_invitation: "Staff invitation",
  user: "User",
  verification: "Verification",
  verification_document: "Verification document",
  webhook_delivery: "Webhook delivery",
  webhook_endpoint: "Webhook endpoint",
};

/** Human label for an audit log target type, in the UI's British spelling. */
export function targetLabel(targetType: string): string {
  return targetLabels[targetType] ?? roleLabel(targetType);
}
