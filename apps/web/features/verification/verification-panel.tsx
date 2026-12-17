"use client";

import { ApiRequestError, type DocumentRequirement, unwrap } from "@kivanta/api-client";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, Clock, FileText, Info, ShieldAlert, Upload } from "lucide-react";
import { useRef } from "react";
import { toast } from "sonner";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemGroup,
  ItemMedia,
  ItemTitle,
} from "@/components/ui/item";
import { Skeleton } from "@/components/ui/skeleton";
import { Spinner } from "@/components/ui/spinner";
import { useActiveMembership, useCan } from "@/features/organizations/org-context";
import { browserApi } from "@/lib/api/browser";
import { formatDate } from "@/lib/format";

const MAX_BYTES = 10 * 1024 * 1024;
const ACCEPT = "application/pdf,image/jpeg,image/png";

function formatSize(bytes: number): string {
  return bytes >= 1024 * 1024
    ? `${(bytes / 1024 / 1024).toFixed(1)} MB`
    : `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

export function VerificationPanel() {
  const { organization } = useActiveMembership();
  const canSubmit = useCan("verification.submit");
  const queryClient = useQueryClient();
  const key = ["verification", organization.id] as const;
  const path = { params: { path: { organization_id: organization.id } } };
  const noun = organization.kind === "business" ? "business" : "organisation";

  const verification = useQuery({
    queryKey: key,
    queryFn: async () =>
      unwrap(await browserApi.GET("/v1/organizations/{organization_id}/verification", path)),
  });
  const refresh = () => queryClient.invalidateQueries({ queryKey: key });

  const upload = useMutation({
    mutationFn: async ({ kind, file }: { kind: string; file: File }) => {
      const form = new FormData();
      form.append("kind", kind);
      form.append("file", file);
      const res = await fetch(
        `/api/proxy/v1/organizations/${organization.id}/verification/documents`,
        { method: "POST", body: form },
      );
      if (!res.ok) throw ApiRequestError.from(res.status, await res.json().catch(() => null));
    },
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: async (documentId: string) => {
      const res = await browserApi.DELETE(
        "/v1/organizations/{organization_id}/verification/documents/{document_id}",
        {
          params: { path: { organization_id: organization.id, document_id: documentId } },
        },
      );
      if (!res.response.ok) throw ApiRequestError.from(res.response.status, res.error);
    },
    onSuccess: refresh,
  });
  const submit = useMutation({
    mutationFn: async () =>
      unwrap(
        await browserApi.POST("/v1/organizations/{organization_id}/verification/submit", path),
      ),
    onSuccess: async () => {
      await refresh();
      toast.success("Submitted for review. We'll email you when it's done.");
    },
  });

  if (verification.isPending) return <Skeleton className="h-96" />;
  if (verification.isError) {
    return (
      <Alert variant="destructive">
        <AlertDescription>{verification.error.message}</AlertDescription>
      </Alert>
    );
  }
  const v = verification.data;
  const editable = v.editable && canSubmit;
  const required = v.requirements.filter((r) => r.required);
  const done = required.filter((r) => r.document).length;

  return (
    <div className="grid gap-6">
      <StatusBanner
        status={v.status}
        reason={v.rejection_reason ?? null}
        reviewedAt={v.reviewed_at ?? null}
        noun={noun}
      />

      <section className="grid gap-3">
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div>
            <h2 className="text-heading">Documents</h2>
            <p className="amount text-ui text-muted-foreground">
              {done} of {required.length} required documents uploaded. PDF, JPG or PNG, up to 10 MB
              each.
            </p>
          </div>
          {v.editable && canSubmit ? (
            <Button onClick={() => submit.mutate()} disabled={!v.can_submit || submit.isPending}>
              {submit.isPending ? <Spinner data-icon="inline-start" /> : null}
              Submit for review
            </Button>
          ) : null}
        </div>
        {submit.isError ? (
          <Alert variant="destructive">
            <AlertDescription>{submit.error.message}</AlertDescription>
          </Alert>
        ) : null}
        <ItemGroup className="gap-3">
          {v.requirements.map((r) => (
            <DocumentRow
              key={r.kind}
              requirement={r}
              editable={editable}
              busy={upload.isPending || remove.isPending}
              onUpload={async (file) => {
                if (file.size > MAX_BYTES) return toast.error("Files can be up to 10 MB.");
                try {
                  await upload.mutateAsync({ kind: r.kind, file });
                  toast.success(`${r.label} uploaded`);
                } catch (error) {
                  toast.error(
                    error instanceof Error ? error.message : "The file couldn't be uploaded.",
                  );
                }
              }}
              onRemove={async (id) => {
                try {
                  await remove.mutateAsync(id);
                } catch (error) {
                  toast.error(
                    error instanceof Error ? error.message : "The file couldn't be removed.",
                  );
                }
              }}
            />
          ))}
        </ItemGroup>
        {!canSubmit ? (
          <p className="text-ui text-muted-foreground">
            Only the owner or an admin can upload documents and submit.
          </p>
        ) : null}
      </section>
    </div>
  );
}

function DocumentRow({
  requirement: r,
  editable,
  busy,
  onUpload,
  onRemove,
}: {
  requirement: DocumentRequirement;
  editable: boolean;
  busy: boolean;
  onUpload: (file: File) => void;
  onRemove: (documentId: string) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  const doc = r.document;
  return (
    <Item variant="outline" className="bg-card">
      <ItemMedia variant="icon">
        {doc ? (
          <CircleCheck className="text-success" aria-label="Uploaded" />
        ) : (
          <FileText aria-hidden />
        )}
      </ItemMedia>
      <ItemContent>
        <ItemTitle>
          {r.label}
          {r.required ? null : <Badge variant="outline">Optional</Badge>}
        </ItemTitle>
        <ItemDescription>
          {doc ? (
            <span className="amount">
              {doc.file_name}, {formatSize(doc.size_bytes)}, uploaded {formatDate(doc.uploaded_at)}
            </span>
          ) : (
            r.description
          )}
        </ItemDescription>
      </ItemContent>
      {editable ? (
        <ItemActions>
          <input
            ref={input}
            type="file"
            accept={ACCEPT}
            className="sr-only"
            aria-label={`Upload ${r.label}`}
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file) onUpload(file);
            }}
          />
          {doc ? (
            <Button
              variant="ghost"
              size="sm"
              className="text-destructive"
              disabled={busy}
              onClick={() => onRemove(doc.id)}
            >
              Remove
            </Button>
          ) : null}
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            onClick={() => input.current?.click()}
          >
            <Upload data-icon="inline-start" /> {doc ? "Replace" : "Upload"}
          </Button>
        </ItemActions>
      ) : null}
    </Item>
  );
}

function StatusBanner({
  status,
  reason,
  reviewedAt,
  noun,
}: {
  status: string;
  reason: string | null;
  reviewedAt: string | null;
  noun: string;
}) {
  switch (status) {
    case "approved":
      return (
        <Alert>
          <CircleCheck className="text-success" />
          <AlertTitle>Your {noun} is verified</AlertTitle>
          <AlertDescription>
            Approved on {formatDate(reviewedAt)}. Documents can no longer be changed.
          </AlertDescription>
        </Alert>
      );
    case "submitted":
    case "in_review":
      return (
        <Alert>
          <Clock />
          <AlertTitle>We&apos;re reviewing your documents</AlertTitle>
          <AlertDescription>
            We&apos;ll email the owner and admins when the review is done. Documents are locked
            until then.
          </AlertDescription>
        </Alert>
      );
    case "rejected":
      return (
        <Alert variant="destructive">
          <ShieldAlert />
          <AlertTitle>We couldn&apos;t verify your {noun} yet</AlertTitle>
          <AlertDescription>
            {reason ? <span className="block">Our reviewer said: “{reason}”</span> : null}
            Update the documents below and submit again.
          </AlertDescription>
        </Alert>
      );
    default:
      return (
        <Alert>
          <Info />
          <AlertTitle>Verify your {noun}</AlertTitle>
          <AlertDescription>
            Upload the documents below, then submit them for review. The Kivanta team checks every
            submission; nothing is approved automatically.
          </AlertDescription>
        </Alert>
      );
  }
}
