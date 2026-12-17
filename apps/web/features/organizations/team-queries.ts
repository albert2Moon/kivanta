"use client";

import { type AssignableRole, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { browserApi } from "@/lib/api/browser";

export const teamKeys = {
  members: (orgId: string) => ["organizations", orgId, "members"] as const,
  invitations: (orgId: string) => ["organizations", orgId, "invitations"] as const,
};

const path = (organization_id: string) => ({ params: { path: { organization_id } } });

export function useMembers(orgId: string) {
  return useQuery({
    queryKey: teamKeys.members(orgId),
    queryFn: async () =>
      unwrap(await browserApi.GET("/v1/organizations/{organization_id}/members", path(orgId))),
  });
}

export function useInvitations(orgId: string) {
  return useQuery({
    queryKey: teamKeys.invitations(orgId),
    queryFn: async () =>
      unwrap(await browserApi.GET("/v1/organizations/{organization_id}/invitations", path(orgId))),
  });
}

/** Mutations for invitations and members; all refresh the team lists. */
export function useTeamMutations(orgId: string) {
  const queryClient = useQueryClient();
  const refresh = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: teamKeys.members(orgId) }),
      queryClient.invalidateQueries({ queryKey: teamKeys.invitations(orgId) }),
    ]);
  const ok = async (result: { error?: unknown; response: Response }) => {
    if (!result.response.ok)
      unwrap({ data: undefined, error: result.error, response: result.response });
  };
  return {
    invite: useMutation({
      mutationFn: async (input: { email: string; role: AssignableRole }) =>
        unwrap(
          await browserApi.POST("/v1/organizations/{organization_id}/invitations", {
            ...path(orgId),
            body: input,
          }),
        ),
      onSuccess: refresh,
    }),
    resend: useMutation({
      mutationFn: async (invitationId: string) =>
        unwrap(
          await browserApi.POST(
            "/v1/organizations/{organization_id}/invitations/{invitation_id}/resend",
            {
              params: { path: { organization_id: orgId, invitation_id: invitationId } },
            },
          ),
        ),
      onSuccess: refresh,
    }),
    revoke: useMutation({
      mutationFn: async (invitationId: string) =>
        ok(
          await browserApi.DELETE(
            "/v1/organizations/{organization_id}/invitations/{invitation_id}",
            {
              params: { path: { organization_id: orgId, invitation_id: invitationId } },
            },
          ),
        ),
      onSuccess: refresh,
    }),
    changeRole: useMutation({
      mutationFn: async ({ userId, role }: { userId: string; role: AssignableRole }) =>
        ok(
          await browserApi.PATCH("/v1/organizations/{organization_id}/members/{user_id}", {
            params: { path: { organization_id: orgId, user_id: userId } },
            body: { role },
          }),
        ),
      onSuccess: refresh,
    }),
    remove: useMutation({
      mutationFn: async (userId: string) =>
        ok(
          await browserApi.DELETE("/v1/organizations/{organization_id}/members/{user_id}", {
            params: { path: { organization_id: orgId, user_id: userId } },
          }),
        ),
      onSuccess: refresh,
    }),
  };
}
