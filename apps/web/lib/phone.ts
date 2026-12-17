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
