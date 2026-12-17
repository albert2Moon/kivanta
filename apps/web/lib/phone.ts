/**
 * Ugandan mobile numbers. Accepts input with or without +256 / leading 0 and
 * displays as `+256 772 418 093` (design system rule). The API stores and
 * validates numbers authoritatively; this is presentation only.
 */
export function formatUgPhone(raw: string): string | null {
  const digits = raw.replace(/[\s\-()]/g, "").replace(/^\+/, "");
  if (!/^\d+$/.test(digits)) return null;
  const national = digits.startsWith("256")
    ? digits.slice(3)
    : digits.startsWith("0")
      ? digits.slice(1)
      : digits;
  if (national.length !== 9 || !national.startsWith("7")) return null;
  return `+256 ${national.slice(0, 3)} ${national.slice(3, 6)} ${national.slice(6)}`;
}

export type Network = "mtn" | "airtel";

/**
 * Network from a Ugandan number's prefix. Provisional (same table as the API's
 * provider router); confirm against the UCC numbering plan before launch. The
 * payer can always change it, because numbers can be ported between networks.
 */
export function detectNetwork(raw: string): Network | null {
  const formatted = formatUgPhone(raw);
  if (!formatted) return null;
  const prefix = formatted.slice(5, 7);
  if (["76", "77", "78"].includes(prefix)) return "mtn";
  if (["70", "74", "75"].includes(prefix)) return "airtel";
  return null;
}
