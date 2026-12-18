"use client";

import { unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { browserApi } from "@/lib/api/browser";
import { useCursorPages } from "@/lib/use-cursor-pages";

const project = (projectId: string) => ({ params: { path: { project_id: projectId } } });

export function usePayments(projectId: string | undefined, environment: string) {
  return useCursorPages({
    queryKey: ["projects", projectId, "payments", "list"],
    filters: environment,
    enabled: Boolean(projectId),
    refetchInterval: 10_000,
    fetchPage: async ({ before, limit }) =>
      unwrap(
        await browserApi.GET("/v1/projects/{project_id}/payments", {
          params: {
            path: { project_id: projectId! },
            query: {
              limit,
              before,
              environment: environment === "all" ? undefined : (environment as "sandbox" | "live"),
            },
          },
        }),
      ),
  });
}

export function usePaymentDetail(projectId: string, paymentId: string | null) {
  return useQuery({
    queryKey: ["projects", projectId, "payments", "detail", paymentId],
    enabled: Boolean(paymentId),
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/projects/{project_id}/payments/{payment_id}", {
          params: { path: { project_id: projectId, payment_id: paymentId! } },
        }),
      ),
  });
}

export function useWebhookEndpoints(projectId: string | undefined) {
  return useQuery({
    queryKey: ["projects", projectId, "webhook-endpoints"],
    enabled: Boolean(projectId),
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/projects/{project_id}/webhook-endpoints", project(projectId!)),
      ),
  });
}

export function useWebhookDeliveries(projectId: string, endpointId: string | null) {
  return useQuery({
    queryKey: ["projects", projectId, "webhook-endpoints", endpointId, "deliveries"],
    enabled: Boolean(endpointId),
    refetchInterval: 15_000,
    queryFn: async () =>
      unwrap(
        await browserApi.GET(
          "/v1/projects/{project_id}/webhook-endpoints/{endpoint_id}/deliveries",
          { params: { path: { project_id: projectId, endpoint_id: endpointId! } } },
        ),
      ),
  });
}

export function useWebhookMutations(projectId: string) {
  const queryClient = useQueryClient();
  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: ["projects", projectId, "webhook-endpoints"] });
  return {
    create: useMutation({
      mutationFn: async (body: { url: string; environment: "sandbox" | "live" }) =>
        unwrap(
          await browserApi.POST("/v1/projects/{project_id}/webhook-endpoints", {
            ...project(projectId),
            body,
          }),
        ),
      onSuccess: refresh,
    }),
    setStatus: useMutation({
      mutationFn: async (input: { endpointId: string; status: "active" | "disabled" }) =>
        unwrap(
          await browserApi.POST(
            "/v1/projects/{project_id}/webhook-endpoints/{endpoint_id}/status",
            {
              params: { path: { project_id: projectId, endpoint_id: input.endpointId } },
              body: { status: input.status },
            },
          ),
        ),
      onSuccess: refresh,
    }),
    rotateSecret: useMutation({
      mutationFn: async (input: { endpointId: string; previousSecretValidHours: number }) =>
        unwrap(
          await browserApi.POST(
            "/v1/projects/{project_id}/webhook-endpoints/{endpoint_id}/rotate-secret",
            {
              params: { path: { project_id: projectId, endpoint_id: input.endpointId } },
              body: { previous_secret_valid_hours: input.previousSecretValidHours },
            },
          ),
        ),
      onSuccess: refresh,
    }),
  };
}
