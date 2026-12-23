"use client";

import type { Route } from "next";
import Link from "next/link";
import { useState, useSyncExternalStore } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

const DISMISS_KEY = "kivanta.mfa-recommendation.dismissed-until";
const SNOOZE_DAYS = 30;

/**
 * A recommendation, never a requirement: suggests turning on two-factor
 * sign-in. "Not now" hides it on this browser for 30 days.
 */
function snoozed(): boolean {
  try {
    return Number(window.localStorage.getItem(DISMISS_KEY) ?? 0) > Date.now();
  } catch {
    return false;
  }
}

function subscribe(onChange: () => void) {
  window.addEventListener("storage", onChange);
  return () => window.removeEventListener("storage", onChange);
}

export function MfaRecommendation({ accountHref }: { accountHref: string }) {
  // Hidden on the server so a dismissed banner never flashes in.
  const hidden = useSyncExternalStore(subscribe, snoozed, () => true);
  const [dismissed, setDismissed] = useState(false);
  if (hidden || dismissed) return null;

  const dismiss = () => {
    try {
      window.localStorage.setItem(
        DISMISS_KEY,
        String(Date.now() + SNOOZE_DAYS * 24 * 60 * 60 * 1000),
      );
    } catch {
      // Storage unavailable: hide for this visit only.
    }
    setDismissed(true);
  };

  return (
    <Alert>
      <AlertTitle>Protect your account with two-factor sign-in</AlertTitle>
      <AlertDescription className="grid gap-3">
        <span>
          Recommended. With a code from your phone as well as your password, nobody who learns your
          password can sign in and reach your payments or payouts.
        </span>
        <span className="flex flex-wrap gap-2">
          <Button
            size="sm"
            render={<Link href={`${accountHref}#security` as Route} />}
            nativeButton={false}
          >
            Turn on two-factor
          </Button>
          <Button size="sm" variant="ghost" onClick={dismiss}>
            Not now
          </Button>
        </span>
      </AlertDescription>
    </Alert>
  );
}
