"use client";

import { ApiRequestError } from "@kivanta/api-client";
import { MutationCache, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useState } from "react";

import { notifyPlanLimit } from "@/components/kivanta/plan-limit";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";

function makeQueryClient() {
  return new QueryClient({
    // Any action refused for the plan offers an upgrade, wherever it happened.
    mutationCache: new MutationCache({ onError: (error) => void notifyPlanLimit(error) }),
    defaultOptions: {
      queries: {
        staleTime: 30_000,
        refetchOnWindowFocus: false,
        // Never retry client errors (4xx); retry transient failures once.
        retry: (count, error) =>
          !(error instanceof ApiRequestError && error.status < 500) && count < 1,
      },
    },
  });
}

/** Data, tooltips and toasts for the signed-in app; marketing pages don't load them. */
export function Providers({ children }: { children: React.ReactNode }) {
  const [queryClient] = useState(makeQueryClient);
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider>
        {children}
        <Toaster position="bottom-right" closeButton />
      </TooltipProvider>
    </QueryClientProvider>
  );
}
