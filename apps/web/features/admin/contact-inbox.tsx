"use client";

import { ApiRequestError, type Schemas, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import { Skeleton } from "@/components/ui/skeleton";
import { browserApi } from "@/lib/api/browser";
import { formatDateTimeEat } from "@/lib/format";

type Message = Schemas["ContactRequest"];

const topicLabels: Record<Message["topic"], string> = {
  getting_started: "Getting started",
  pricing: "Pricing",
  developers: "Developers and the API",
  partnerships: "Partnerships",
  support: "Help with an account",
  other: "Something else",
};

export function ContactInbox() {
  const [showHandled, setShowHandled] = useState(false);
  const queryClient = useQueryClient();
  const messages = useQuery({
    queryKey: ["admin", "contact-requests", showHandled],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/contact-requests", {
          params: { query: { all: showHandled } },
        }),
      ),
  });
  const handled = useMutation({
    mutationFn: async (id: string) => {
      const result = await browserApi.POST("/v1/admin/contact-requests/{request_id}/handled", {
        params: { path: { request_id: id } },
      });
      if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
    },
    onSuccess: () => {
      toast.success("Marked as handled");
      queryClient.invalidateQueries({ queryKey: ["admin", "contact-requests"] });
    },
    onError: (e) => toast.error(e.message),
  });

  return (
    <div className="grid gap-4">
      <div>
        <Button variant="outline" size="sm" onClick={() => setShowHandled((v) => !v)}>
          {showHandled ? "Show open messages only" : "Show handled messages too"}
        </Button>
      </div>
      {messages.isPending ? (
        <Skeleton className="h-32" />
      ) : messages.isError ? null : messages.data.length === 0 ? (
        <Empty className="border border-border bg-card">
          <EmptyHeader>
            <EmptyTitle>No open messages</EmptyTitle>
            <EmptyDescription>
              Messages from the contact form appear here, and every super admin gets an email.
            </EmptyDescription>
          </EmptyHeader>
        </Empty>
      ) : (
        <ul className="grid gap-4">
          {messages.data.map((m) => (
            <li key={m.id} className="rounded-xl border border-border bg-card p-5">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                  <p className="text-body font-medium">
                    {m.name}
                    {m.business ? (
                      <span className="font-normal text-muted-foreground">, {m.business}</span>
                    ) : null}
                  </p>
                  <p className="text-ui text-muted-foreground">
                    <a
                      className="text-foreground underline underline-offset-4"
                      href={`mailto:${m.email}`}
                    >
                      {m.email}
                    </a>
                    {m.phone ? <>, {m.phone}</> : null}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <Badge variant="outline">{topicLabels[m.topic]}</Badge>
                  <span className="text-caption text-muted-foreground">
                    {formatDateTimeEat(m.created_at)}
                  </span>
                </div>
              </div>
              <p className="mt-3 text-body whitespace-pre-wrap">{m.message}</p>
              <div className="mt-4">
                {m.handled_at ? (
                  <span className="text-caption text-muted-foreground">
                    Handled {formatDateTimeEat(m.handled_at)}
                  </span>
                ) : (
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={handled.isPending}
                    onClick={() => handled.mutate(m.id)}
                  >
                    <Check data-icon="inline-start" /> Mark handled
                  </Button>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
