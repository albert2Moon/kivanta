import { Clock, ShieldAlert, ShieldCheck, ShieldQuestion } from "lucide-react";

import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Badge } from "@/components/ui/badge";

/** Verification is not a payment outcome: neutral outline badge, icon + word. Only rejection (blocking) is red. */
export function VerificationBadge({ status }: { status: string }) {
  switch (status) {
    case "verified":
      return (
        <Badge variant="outline">
          <ShieldCheck aria-hidden /> Verified
        </Badge>
      );
    case "pending":
      return (
        <Badge variant="outline">
          <Clock aria-hidden /> Verification pending
        </Badge>
      );
    case "rejected":
      return (
        <Badge variant="destructive">
          <ShieldAlert aria-hidden /> Verification rejected
        </Badge>
      );
    default:
      return (
        <Badge variant="outline">
          <ShieldQuestion aria-hidden /> Unverified
        </Badge>
      );
  }
}

/** Gold means "not real money": sandbox keys use the test label; live is a neutral outline badge. */
export function EnvironmentBadge({ environment }: { environment: string }) {
  return environment === "live" ? (
    <Badge variant="outline">Live</Badge>
  ) : (
    <TestDataLabel>Test</TestDataLabel>
  );
}
