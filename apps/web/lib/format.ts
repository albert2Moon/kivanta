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
export function roleLabel(role: string): string {
  const label = role.replace(/^(org|platform)_/, "").replace(/_/g, " ");
  return label.charAt(0).toUpperCase() + label.slice(1);
}
