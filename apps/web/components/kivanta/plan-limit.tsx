"use client";

import { ApiRequestError } from "@kivanta/api-client";
import { toast } from "sonner";

/** The Billing page for the dashboard the user is in. */
export function billingPath(pathname: string) {
  return pathname.startsWith("/dashboard/developer")
    ? "/dashboard/developer/billing"
    : "/dashboard/business/billing";
}

/**
 * If `error` is `plan_limit_reached`, shows what was reached with an Upgrade
 * button to the Billing page and returns true. The API decides the limit; this
 * only explains it.
 */
export function notifyPlanLimit(error: unknown): boolean {
  if (!(error instanceof ApiRequestError) || error.code !== "plan_limit_reached") return false;
  const limit = error.planLimit;
  const upgrade = limit?.upgrade_to;
  toast.error(limit?.message ?? error.message, {
    id: "plan-limit",
    description: upgrade ? `${upgrade} allows more.` : "Contact Kivanta to raise this limit.",
    action: upgrade
      ? {
          label: "Upgrade",
          onClick: () => {
            window.location.assign(billingPath(window.location.pathname));
          },
        }
      : undefined,
  });
  return true;
}
