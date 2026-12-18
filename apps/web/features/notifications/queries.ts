"use client";

import { unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { browserApi } from "@/lib/api/browser";
import { useCursorPages } from "@/lib/use-cursor-pages";

const org = (organizationId: string) => ({
  params: { path: { organization_id: organizationId } },
});

export function useCredits(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "credits"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/credits", org(organizationId)),
      ),
  });
}

export function useCreditHistory(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "credits", "transactions"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET(
          "/v1/organizations/{organization_id}/credits/transactions",
          org(organizationId),
        ),
      ),
  });
}

export function useCreditPurchases(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "credits", "purchases"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET(
          "/v1/organizations/{organization_id}/credits/purchases",
          org(organizationId),
        ),
      ),
  });
}

/** Polls a purchase until its payment is settled; refreshes balances when credited. */
export function useCreditPurchase(organizationId: string, purchaseId: string | null) {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: ["organizations", organizationId, "credits", "purchases", purchaseId],
    enabled: Boolean(purchaseId),
    refetchInterval: (query) =>
      ["created", "pending"].includes(query.state.data?.payment_status ?? "pending") ? 3000 : false,
    queryFn: async () => {
      const purchase = unwrap(
        await browserApi.GET(
          "/v1/organizations/{organization_id}/credits/purchases/{purchase_id}",
          {
            params: { path: { organization_id: organizationId, purchase_id: purchaseId! } },
          },
        ),
      );
      if (purchase.status === "credited") {
        void queryClient.invalidateQueries({
          queryKey: ["organizations", organizationId, "credits"],
        });
      }
      return purchase;
    },
  });
}

export function useBuyBundle(organizationId: string) {
  return useMutation({
    mutationFn: async (input: { key: string; bundle: string; phone: string }) =>
      unwrap(
        await browserApi.POST("/v1/organizations/{organization_id}/credits/purchases", {
          ...org(organizationId),
          headers: { "Idempotency-Key": input.key },
          body: { bundle: input.bundle, phone: input.phone },
        }),
      ),
  });
}

export function useMessages(organizationId: string, projectId?: string) {
  return useCursorPages({
    queryKey: ["organizations", organizationId, "messages", "list"],
    filters: projectId ?? "all",
    refetchInterval: 10_000,
    fetchPage: async ({ before, limit }) =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/messages", {
          params: {
            path: { organization_id: organizationId },
            query: { limit, before, project_id: projectId },
          },
        }),
      ),
  });
}

export function useMessage(organizationId: string, messageId: string | null) {
  return useQuery({
    queryKey: ["organizations", organizationId, "messages", "detail", messageId],
    enabled: Boolean(messageId),
    refetchInterval: (query) =>
      ["queued", "sent"].includes(query.state.data?.status ?? "queued") ? 5000 : false,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/messages/{message_id}", {
          params: { path: { organization_id: organizationId, message_id: messageId! } },
        }),
      ),
  });
}

export function useSendMessage(organizationId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: {
      channel: "sms" | "email";
      to: string;
      subject?: string;
      body?: string;
      template_id?: string;
      variables?: Record<string, string>;
    }) =>
      unwrap(
        await browserApi.POST("/v1/organizations/{organization_id}/messages", {
          ...org(organizationId),
          body,
        }),
      ),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["organizations", organizationId] }),
  });
}

export function useNotificationSettings(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "notification-settings"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET(
          "/v1/organizations/{organization_id}/notification-settings",
          org(organizationId),
        ),
      ),
  });
}

export function useUpdateNotificationSettings(organizationId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: {
      sms_receipts: boolean;
      invoice_reminders?: boolean;
      invoice_reminder_template_id?: string | null;
    }) =>
      unwrap(
        await browserApi.PUT("/v1/organizations/{organization_id}/notification-settings", {
          ...org(organizationId),
          body,
        }),
      ),
    onSuccess: (data) =>
      queryClient.setQueryData(["organizations", organizationId, "notification-settings"], data),
  });
}

export type TemplateInput = {
  name: string;
  channel: "sms" | "email";
  subject?: string;
  body: string;
};

export function useMessageTemplates(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "message-templates"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET(
          "/v1/organizations/{organization_id}/message-templates",
          org(organizationId),
        ),
      ),
  });
}

export function useSaveTemplate(organizationId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, body }: { id?: string; body: TemplateInput }) =>
      id
        ? unwrap(
            await browserApi.PUT(
              "/v1/organizations/{organization_id}/message-templates/{template_id}",
              { params: { path: { organization_id: organizationId, template_id: id } }, body },
            ),
          )
        : unwrap(
            await browserApi.POST("/v1/organizations/{organization_id}/message-templates", {
              ...org(organizationId),
              body,
            }),
          ),
    onSuccess: () =>
      queryClient.invalidateQueries({
        queryKey: ["organizations", organizationId, "message-templates"],
      }),
  });
}

export function useDeleteTemplate(organizationId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) => {
      const res = await browserApi.DELETE(
        "/v1/organizations/{organization_id}/message-templates/{template_id}",
        { params: { path: { organization_id: organizationId, template_id: id } } },
      );
      if (res.error) unwrap(res);
    },
    onSuccess: () =>
      queryClient.invalidateQueries({
        queryKey: ["organizations", organizationId, "message-templates"],
      }),
  });
}

export function useProjectCredits(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "credits", "projects"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET(
          "/v1/organizations/{organization_id}/project-credits",
          org(organizationId),
        ),
      ),
  });
}

export function useMoveProjectCredits(organizationId: string) {
  const queryClient = useQueryClient();
  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: ["organizations", organizationId, "credits"] });
  return {
    move: useMutation({
      mutationFn: async (input: {
        projectId: string;
        action: "allocate" | "return";
        kind: "sms" | "email";
        credits: number;
      }) =>
        unwrap(
          await browserApi.POST(
            "/v1/organizations/{organization_id}/projects/{project_id}/credits",
            {
              params: { path: { organization_id: organizationId, project_id: input.projectId } },
              body: { action: input.action, kind: input.kind, credits: input.credits },
            },
          ),
        ),
      onSuccess: refresh,
    }),
    close: useMutation({
      mutationFn: async (input: { projectId: string; kind: "sms" | "email" }) =>
        unwrap(
          await browserApi.DELETE(
            "/v1/organizations/{organization_id}/projects/{project_id}/credits/{kind}",
            {
              params: {
                path: {
                  organization_id: organizationId,
                  project_id: input.projectId,
                  kind: input.kind,
                },
              },
            },
          ),
        ),
      onSuccess: refresh,
    }),
  };
}
