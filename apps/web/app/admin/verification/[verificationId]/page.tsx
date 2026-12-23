import { ExternalLink, FileText } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { StatusText, sentenceCase } from "@/components/kivanta/status-text";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemGroup,
  ItemMedia,
  ItemTitle,
} from "@/components/ui/item";
import { WorkPanel } from "@/features/admin/casework";
import { DecisionPanel } from "@/features/verification/decision-panel";
import { getSession, serverApi } from "@/lib/api/server";
import { countries } from "@/lib/countries";
import { formatDate, formatDateTimeEat } from "@/lib/format";

const profileLabels: Record<string, string> = {
  use_case: "Use case",
  registration_type: "Registration type",
  category: "Category",
  business_email: "Business email",
  business_phone: "Business phone",
  address: "Address",
  representative_name: "Authorised representative",
};

export default async function VerificationReviewPage({
  params,
}: {
  params: Promise<{ verificationId: string }>;
}) {
  const { verificationId } = await params;
  const session = await getSession();
  const api = await serverApi();
  const { data, response } = await api.GET("/v1/admin/verifications/{verification_id}", {
    params: { path: { verification_id: verificationId } },
  });
  if (response.status === 404 || !data) notFound();
  const v = data.data;
  const canDecide = session?.platform.permissions.includes("platform.verification.review") ?? false;
  const waiting = v.status === "submitted" || v.status === "in_review";
  const profile = Object.entries(v.organization_profile ?? {}).filter(([, value]) => value);

  return (
    <div className="grid gap-6">
      <Link
        href={"/admin/verification" as Route}
        className="text-ui text-muted-foreground hover:text-foreground"
      >
        ← Verification queue
      </Link>
      <PageHeader
        title={v.organization_name}
        description={`${v.organization_kind === "business" ? "Business" : "Developer"} verification, submitted ${formatDateTimeEat(v.submitted_at)}`}
        actions={
          <StatusText tone={v.status === "rejected" ? "blocked" : waiting ? "off" : "on"}>
            {sentenceCase(v.status)}
          </StatusText>
        }
      />
      <div className="grid items-start gap-6 lg:grid-cols-[1fr_24rem]">
        <div className="grid gap-6">
          <Card>
            <CardHeader>
              <CardTitle>Documents</CardTitle>
            </CardHeader>
            <CardContent>
              <ItemGroup className="gap-3">
                {v.requirements.map((r) => (
                  <Item key={r.kind} variant="outline">
                    <ItemMedia variant="icon">
                      <FileText aria-hidden />
                    </ItemMedia>
                    <ItemContent>
                      <ItemTitle>
                        {r.label}
                        {r.required ? null : <Badge variant="outline">Optional</Badge>}
                      </ItemTitle>
                      <ItemDescription>
                        {r.document
                          ? `${r.document.file_name}, uploaded ${formatDate(r.document.uploaded_at)} by ${r.document.uploaded_by_name}`
                          : "Not provided"}
                      </ItemDescription>
                    </ItemContent>
                    {r.document && canDecide ? (
                      <ItemActions>
                        <Button
                          variant="outline"
                          size="sm"
                          render={
                            <a
                              href={`/api/proxy/v1/admin/verifications/${v.id}/documents/${r.document.id}`}
                              target="_blank"
                              rel="noopener noreferrer"
                            />
                          }
                          nativeButton={false}
                        >
                          View <ExternalLink data-icon="inline-end" />
                        </Button>
                      </ItemActions>
                    ) : null}
                  </Item>
                ))}
              </ItemGroup>
              {canDecide ? (
                <p className="mt-3 text-caption text-muted-foreground">
                  Each document you open is recorded in the audit log.
                </p>
              ) : null}
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>Organisation</CardTitle>
            </CardHeader>
            <CardContent>
              <dl className="grid gap-x-8 gap-y-4 sm:grid-cols-2">
                <Detail label="Owner" value={`${v.owner_name} (${v.owner_email})`} />
                <Detail
                  label="Country"
                  value={countries.find((c) => c.code === v.country_code)?.name ?? v.country_code}
                />
                <Detail label="Created" value={formatDate(v.organization_created_at)} />
                <Detail label="Submitted by" value={v.submitted_by_name ?? "—"} />
                {profile.map(([k, value]) => (
                  <Detail key={k} label={profileLabels[k] ?? k} value={String(value)} />
                ))}
              </dl>
            </CardContent>
          </Card>
        </div>
        <div className="grid gap-6">
          <Card>
            <CardHeader>
              <CardTitle>Decision</CardTitle>
            </CardHeader>
            <CardContent className="grid gap-4">
              {waiting ? (
                canDecide ? (
                  <DecisionPanel verificationId={v.id} organizationName={v.organization_name} />
                ) : (
                  <p className="text-ui text-muted-foreground">
                    Your role can view submissions but not decide on them.
                  </p>
                )
              ) : (
                <Alert variant={v.status === "rejected" ? "destructive" : "default"}>
                  <AlertTitle>
                    {sentenceCase(v.status)}
                    {v.reviewed_by_name ? ` by ${v.reviewed_by_name}` : ""}
                  </AlertTitle>
                  <AlertDescription>
                    {formatDateTimeEat(v.reviewed_at)}
                    {v.reviewer_notes ? (
                      <span className="mt-1 block">“{v.reviewer_notes}”</span>
                    ) : null}
                  </AlertDescription>
                </Alert>
              )}
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle>Work</CardTitle>
            </CardHeader>
            <CardContent>
              <WorkPanel target="verification" id={v.id} />
            </CardContent>
          </Card>
        </div>
      </div>
    </div>
  );
}

function Detail({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0">
      <dt className="text-caption text-muted-foreground">{label}</dt>
      <dd className="mt-0.5 text-ui break-words">{value}</dd>
    </div>
  );
}
