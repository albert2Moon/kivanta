import { Badge, TestDataLabel } from "@kivanta/ui";
import { Clock, ShieldAlert, ShieldCheck, ShieldQuestion } from "lucide-react";

/**
 * Verification is not a payment outcome, so it stays neutral (icon + word).
 * Only a rejection, which blocks the organization, uses `destructive`.
 */
export function VerificationBadge({ status }: { status: string }) {
  switch (status) {
    case "verified":
      return <Badge icon={<ShieldCheck aria-hidden />}>Verified</Badge>;
    case "pending":
      return <Badge icon={<Clock aria-hidden />}>Verification pending</Badge>;
    case "rejected":
      return (
        <Badge tone="destructive" icon={<ShieldAlert aria-hidden />}>
          Verification rejected
        </Badge>
      );
    default:
      return <Badge icon={<ShieldQuestion aria-hidden />}>Unverified</Badge>;
  }
}

/** Gold always means "not real money": sandbox uses the test label; live is neutral. */
export function EnvironmentBadge({ environment }: { environment: string }) {
  return environment === "live" ? <Badge>Live</Badge> : <TestDataLabel />;
}
