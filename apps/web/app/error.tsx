"use client";

import { Button } from "@kivanta/ui";
import { useEffect } from "react";

export default function GlobalError({
  error,
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  useEffect(() => {
    console.error(error);
  }, [error]);
  return (
    <main
      id="main"
      role="alert"
      className="flex min-h-[60dvh] flex-col items-center justify-center px-4 text-center"
    >
      <h1 className="text-heading">Something went wrong</h1>
      <p className="mt-2 max-w-sm text-ui text-muted-foreground">
        The page could not be loaded. If this persists, the API may be unavailable.
        {error.digest ? (
          <span className="mt-1 block font-mono text-caption">Reference: {error.digest}</span>
        ) : null}
      </p>
      <Button variant="outline" className="mt-6" onClick={reset}>
        Try again
      </Button>
    </main>
  );
}
