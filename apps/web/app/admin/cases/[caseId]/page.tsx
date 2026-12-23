import type { Metadata, Route } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { categoryLabel, CaseView } from "@/features/admin/casework";
import { serverApi } from "@/lib/api/server";

export const metadata: Metadata = { title: "Case" };

export default async function Page({ params }: { params: Promise<{ caseId: string }> }) {
  const { caseId } = await params;
  const api = await serverApi();
  const { data } = await api.GET("/v1/admin/cases/{case_id}", {
    params: { path: { case_id: caseId } },
  });
  if (!data) notFound();
  const c = data.data;
  return (
    <div className="grid gap-6">
      <Link
        href={"/admin/cases" as Route}
        className="text-ui text-muted-foreground hover:text-foreground"
      >
        ← Cases
      </Link>
      <PageHeader title={c.subject} description={`${c.reference} · ${categoryLabel[c.category]}`} />
      <CaseView caseId={caseId} />
    </div>
  );
}
