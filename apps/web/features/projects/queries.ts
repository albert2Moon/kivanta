"use client";

import { unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { browserApi } from "@/lib/api/browser";

export const projectKeys = {
  list: (organizationId: string) => ["projects", organizationId] as const,
  apiKeys: (projectId: string) => ["projects", projectId, "api-keys"] as const,
};

export function useProjects(organizationId: string) {
  return useQuery({
    queryKey: projectKeys.list(organizationId),
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/projects", {
          params: { query: { organization_id: organizationId } },
        }),
      ),
  });
}

export function useCreateProject(organizationId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (input: { name: string; description?: string }) =>
      unwrap(
        await browserApi.POST("/v1/projects", {
          body: { organization_id: organizationId, ...input },
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: projectKeys.list(organizationId) }),
  });
}

export function useApiKeys(projectId: string) {
  return useQuery({
    queryKey: projectKeys.apiKeys(projectId),
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/projects/{project_id}/api-keys", {
          params: { path: { project_id: projectId } },
        }),
      ),
  });
}

export function useCreateApiKey(projectId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (input: { name: string; environment: "sandbox" | "live" }) =>
      unwrap(
        await browserApi.POST("/v1/projects/{project_id}/api-keys", {
          params: { path: { project_id: projectId } },
          body: input,
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: projectKeys.apiKeys(projectId) }),
  });
}

export function useRevokeApiKey(projectId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (keyId: string) =>
      unwrap(
        await browserApi.DELETE("/v1/projects/{project_id}/api-keys/{key_id}", {
          params: { path: { project_id: projectId, key_id: keyId } },
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: projectKeys.apiKeys(projectId) }),
  });
}

export function useUpdateProject(projectId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (input: { name: string; description?: string }) =>
      unwrap(
        await browserApi.PATCH("/v1/projects/{project_id}", {
          params: { path: { project_id: projectId } },
          body: input,
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["projects"] }),
  });
}

export function useSetProjectStatus(projectId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (status: "active" | "archived") =>
      unwrap(
        await browserApi.POST("/v1/projects/{project_id}/status", {
          params: { path: { project_id: projectId } },
          body: { status },
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["projects"] }),
  });
}
