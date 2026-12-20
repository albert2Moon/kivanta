/**
 * Facts about Kivanta shown on the public site. Only fill a value in once the
 * founder has confirmed it; `null` hides whatever depends on it. Never put
 * guesses or "[PLACEHOLDER]" text here: the build fails if that renders.
 */
export const site = {
  name: "Kivanta",
  /** Registered legal entity; `null` until the company is registered. */
  legalName: null as string | null,
  /** Company registration number; `null` until registered. */
  registrationNumber: null as string | null,
  /** Licence and regulator wording; `null` hides the Licence row. */
  licence: null as string | null,
  /** Where held payments sit during the 24–48 hours (a trust account is planned). */
  heldFundsLocation: null as string | null,
  city: "Kampala",
  supportEmail: "support@kivanta.com",
  /** Local format for display; `supportPhoneIntl` is used in tel: and WhatsApp links. */
  supportPhone: "0789 874 647",
  supportPhoneIntl: "256789874647",
  /** Partnerships contact; `null` hides it on the Contact page. */
  partnershipsEmail: null as string | null,
  /** Final, reviewed terms and privacy notice are published. */
  legalPagesFinal: false,
  /** Licensed MTN and Airtel logos may be shown (no permission yet: plain names). */
  // Permission to use MTN and Airtel logos (owner, 2026-12-20).
  networkLogosLicensed: true,
} as const;

/** Public site address, for links in previews shared on WhatsApp. */
export const siteUrl = process.env.NEXT_PUBLIC_SITE_URL ?? "http://localhost:3000";

/** Said wherever the site says "get paid" or that a payment arrives. */
export const holdLine =
  "Paid out to your mobile money number within 48 hours (24 hours once your business is established).";

/** Official logo paths, or null until the files are in public/networks/. */
export const networkLogos = {
  mtn: site.networkLogosLicensed ? process.env.NEXT_PUBLIC_MTN_LOGO || null : null,
  airtel: site.networkLogosLicensed ? process.env.NEXT_PUBLIC_AIRTEL_LOGO || null : null,
} as const;
