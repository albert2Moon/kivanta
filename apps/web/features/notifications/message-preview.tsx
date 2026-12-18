"use client";

import { unwrap, type MessagePreview } from "@kivanta/api-client";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Skeleton } from "@/components/ui/skeleton";
import { browserApi } from "@/lib/api/browser";

export type PreviewRequest = {
  channel?: "sms" | "email";
  subject?: string;
  body?: string;
  template_id?: string;
  variables?: Record<string, string>;
  automatic?: "payment_receipt" | "invoice_reminder";
};

/** Where previews are rendered: for an organisation, or Control (Kivanta's defaults). */
export type PreviewScope = { organizationId: string } | "control";

function useDebounced<T>(value: T, ms: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setDebounced(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return debounced;
}

/** The message as the server will send it (debounced while typing). */
export function useMessagePreview(scope: PreviewScope, request: PreviewRequest | null) {
  const debounced = useDebounced(request, 350);
  const key = scope === "control" ? "control" : scope.organizationId;
  return useQuery({
    queryKey: ["message-preview", key, debounced],
    enabled: debounced !== null,
    placeholderData: keepPreviousData,
    queryFn: async () => {
      const body = debounced!;
      return scope === "control"
        ? unwrap(await browserApi.POST("/v1/admin/message-previews", { body }))
        : unwrap(
            await browserApi.POST("/v1/organizations/{organization_id}/message-previews", {
              params: { path: { organization_id: scope.organizationId } },
              body,
            }),
          );
    },
  });
}

/** An SMS as a phone message bubble, or an email with its subject. */
export function MessagePreviewView({ preview }: { preview: MessagePreview }) {
  if (preview.channel === "sms") {
    return (
      <div className="grid gap-2 rounded-md border border-border bg-muted p-3">
        <span className="text-caption text-muted-foreground">SMS to the customer&apos;s phone</span>
        <p className="max-w-[85%] whitespace-pre-wrap break-words rounded-lg border border-border bg-card p-3 text-body">
          {preview.body}
        </p>
        <span className="text-caption text-muted-foreground">
          {preview.characters.toLocaleString("en-UG")} characters · {preview.credits} SMS credit
          {preview.credits === 1 ? "" : "s"}
        </span>
      </div>
    );
  }
  return (
    <div className="grid gap-0 overflow-hidden rounded-md border border-border">
      <div className="grid gap-0.5 border-b border-border bg-muted px-3 py-2">
        <span className="text-caption text-muted-foreground">Email · Subject</span>
        <span className="text-ui font-medium">{preview.subject}</span>
      </div>
      <p className="whitespace-pre-wrap break-words bg-card p-3 text-body">{preview.body}</p>
      <span className="border-t border-border px-3 py-2 text-caption text-muted-foreground">
        Plain-text email · 1 email credit
      </span>
    </div>
  );
}

/** Preview block with loading and error states. */
export function MessagePreviewPanel({
  scope,
  request,
  label = "Preview",
  note,
}: {
  scope: PreviewScope;
  request: PreviewRequest | null;
  label?: string;
  note?: string;
}) {
  const preview = useMessagePreview(scope, request);
  return (
    <section className="grid min-w-0 content-start gap-2" aria-label={label}>
      <h3 className="text-ui font-medium">{label}</h3>
      {request === null ? (
        <p className="text-caption text-muted-foreground">Write a message to see it here.</p>
      ) : preview.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{preview.error.message}</AlertDescription>
        </Alert>
      ) : preview.data ? (
        <MessagePreviewView preview={preview.data} />
      ) : (
        <Skeleton className="h-24" />
      )}
      {note ? <p className="text-caption text-muted-foreground">{note}</p> : null}
    </section>
  );
}
