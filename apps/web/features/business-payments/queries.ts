"use client";

import { unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { browserApi } from "@/lib/api/browser";
import { useCursorPages } from "@/lib/use-cursor-pages";

const org = (organizationId: string) => ({
  params: { path: { organization_id: organizationId } },
});

type Status = "created" | "pending" | "succeeded" | "failed" | "cancelled" | "expired";

export function useBusinessPayments(
  organizationId: string,
  filter: { branch: string; status: string },
) {
  return useCursorPages({
    queryKey: ["organizations", organizationId, "payments", "list"],
    filters: filter,
    refetchInterval: 10_000,
    fetchPage: async ({ before, limit }) =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/payments", {
          params: {
            path: { organization_id: organizationId },
            query: {
              limit,
              before,
              branch_id: filter.branch === "all" ? undefined : filter.branch,
              status: filter.status === "all" ? undefined : (filter.status as Status),
            },
          },
        }),
      ),
  });
}

export function useBusinessPayment(organizationId: string, paymentId: string | null, poll = false) {
  return useQuery({
    queryKey: ["organizations", organizationId, "payments", "detail", paymentId],
    enabled: Boolean(paymentId),
    refetchInterval: (query) =>
      poll && ["created", "pending"].includes(query.state.data?.payment.status ?? "pending")
        ? 3000
        : false,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/payments/{payment_id}", {
          params: { path: { organization_id: organizationId, payment_id: paymentId! } },
        }),
      ),
  });
}

export function usePaymentSummary(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "payment-summary"],
    refetchInterval: 15_000,
    queryFn: async () =>
      unwrap(
        await browserApi.GET(
          "/v1/organizations/{organization_id}/payment-summary",
          org(organizationId),
        ),
      ),
  });
}

export function useRequestPayment(organizationId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (input: {
      key: string;
      body: { amount_minor: number; phone: string; description: string; branch_id?: string };
    }) =>
      unwrap(
        await browserApi.POST("/v1/organizations/{organization_id}/payments", {
          ...org(organizationId),
          headers: { "Idempotency-Key": input.key },
          body: input.body,
        }),
      ),
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: ["organizations", organizationId, "payments"] }),
  });
}

export function usePaymentLinks(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "payment-links"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET(
          "/v1/organizations/{organization_id}/payment-links",
          org(organizationId),
        ),
      ),
  });
}

export function usePaymentLinkMutations(organizationId: string) {
  const queryClient = useQueryClient();
  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: ["organizations", organizationId, "payment-links"] });
  return {
    create: useMutation({
      mutationFn: async (body: {
        title: string;
        description?: string;
        amount_minor?: number;
        branch_id?: string;
      }) =>
        unwrap(
          await browserApi.POST("/v1/organizations/{organization_id}/payment-links", {
            ...org(organizationId),
            body,
          }),
        ),
      onSuccess: refresh,
    }),
    setStatus: useMutation({
      mutationFn: async (input: { linkId: string; status: "active" | "disabled" }) =>
        unwrap(
          await browserApi.POST(
            "/v1/organizations/{organization_id}/payment-links/{link_id}/status",
            {
              params: { path: { organization_id: organizationId, link_id: input.linkId } },
              body: { status: input.status },
            },
          ),
        ),
      onSuccess: refresh,
    }),
    branchQr: useMutation({
      mutationFn: async (branchId: string) =>
        unwrap(
          await browserApi.POST(
            "/v1/organizations/{organization_id}/branches/{branch_id}/qr-link",
            { params: { path: { organization_id: organizationId, branch_id: branchId } } },
          ),
        ),
      onSuccess: refresh,
    }),
  };
}

export function useBranches(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "branches"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/branches", org(organizationId)),
      ),
  });
}

/** Public URL of a payment link, on this site. */
export function linkUrl(slug: string) {
  return `${window.location.origin}/pay/${slug}`;
}

export function useInvoices(organizationId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "invoices"],
    refetchInterval: 15_000,
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/invoices", org(organizationId)),
      ),
  });
}

export function useInvoiceMutations(organizationId: string) {
  const queryClient = useQueryClient();
  const refresh = () =>
    queryClient.invalidateQueries({ queryKey: ["organizations", organizationId, "invoices"] });
  return {
    create: useMutation({
      mutationFn: async (body: {
        customer_name: string;
        customer_phone?: string;
        customer_email?: string;
        items: { description: string; quantity: number; unit_amount_minor: number }[];
        due_date?: string;
        note?: string;
      }) =>
        unwrap(
          await browserApi.POST("/v1/organizations/{organization_id}/invoices", {
            ...org(organizationId),
            body,
          }),
        ),
      onSuccess: refresh,
    }),
    void: useMutation({
      mutationFn: async (invoiceId: string) =>
        unwrap(
          await browserApi.POST("/v1/organizations/{organization_id}/invoices/{invoice_id}/void", {
            params: { path: { organization_id: organizationId, invoice_id: invoiceId } },
          }),
        ),
      onSuccess: refresh,
    }),
    latePayment: useMutation({
      mutationFn: async ({
        invoiceId,
        decision,
      }: {
        invoiceId: string;
        decision: "keep" | "refund";
      }) =>
        unwrap(
          await browserApi.POST(
            "/v1/organizations/{organization_id}/invoices/{invoice_id}/late-payment",
            {
              params: { path: { organization_id: organizationId, invoice_id: invoiceId } },
              body: { decision },
            },
          ),
        ),
      onSuccess: refresh,
    }),
  };
}

export function useDailyReport(organizationId: string, from: string, to: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "reports", "daily", from, to],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/organizations/{organization_id}/reports/daily", {
          params: { path: { organization_id: organizationId }, query: { from, to } },
        }),
      ),
  });
}

export const invoiceNumber = (n: number) => `INV-${String(n).padStart(4, "0")}`;

export function useInvoiceReminders(organizationId: string, invoiceId: string) {
  return useQuery({
    queryKey: ["organizations", organizationId, "invoices", invoiceId, "reminders"],
    queryFn: async () =>
      unwrap(
        await browserApi.GET(
          "/v1/organizations/{organization_id}/invoices/{invoice_id}/reminders",
          { params: { path: { organization_id: organizationId, invoice_id: invoiceId } } },
        ),
      ),
  });
}

export function useSendInvoiceReminder(organizationId: string, invoiceId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST(
          "/v1/organizations/{organization_id}/invoices/{invoice_id}/reminders",
          { params: { path: { organization_id: organizationId, invoice_id: invoiceId } } },
        ),
      ),
    onSuccess: () =>
      queryClient.invalidateQueries({
        queryKey: ["organizations", organizationId, "invoices", invoiceId, "reminders"],
      }),
  });
}
