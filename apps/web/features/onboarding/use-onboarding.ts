"use client";

import { type OnboardingRecord, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import type { AccountType, StepKey } from "@/features/onboarding/steps";
import { browserApi } from "@/lib/api/browser";

export const onboardingKey = ["onboarding"] as const;

export function useOnboarding() {
  return useQuery({
    queryKey: onboardingKey,
    queryFn: async () => unwrap(await browserApi.GET("/v1/onboarding")) ?? null,
  });
}

export function useSaveOnboarding() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (input: {
      account_type: AccountType;
      current_step: StepKey;
      data: Record<string, string>;
    }) => unwrap(await browserApi.PUT("/v1/onboarding", { body: input })),
    onSuccess: (record) => queryClient.setQueryData<OnboardingRecord | null>(onboardingKey, record),
  });
}

export function draftData(record: OnboardingRecord | null | undefined): Record<string, string> {
  const data = (record?.data ?? {}) as Record<string, unknown>;
  return Object.fromEntries(
    Object.entries(data).filter((e): e is [string, string] => typeof e[1] === "string"),
  );
}
