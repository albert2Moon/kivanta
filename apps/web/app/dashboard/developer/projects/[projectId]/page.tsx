import { Badge, Card, CardBody, CardHeader, PageHeader, TestDataLabel } from "@kivanta/ui";
import { ChevronLeft } from "lucide-react";
import Link from "next/link";
import { notFound } from "next/navigation";

import { ApiKeysPanel } from "@/features/projects/api-keys-panel";
import { serverApi } from "@/lib/api/server";
import { formatDate } from "@/lib/format";

export default async function ProjectPage({ params }: { params: Promise<{ projectId: string }> }) {
  const { projectId } = await params;
  const api = await serverApi();
  const { data, response } = await api.GET("/v1/projects/{project_id}", {
    params: { path: { project_id: projectId } },
  });
  // The API reports other tenants' projects as missing, exactly like nonexistent ones.
  if (response.status === 404 || !data) notFound();
  const project = data.data;

  return (
    <>
      <Link
        href="/dashboard/developer/projects"
        className="mb-4 inline-flex items-center gap-1 text-ui text-muted-foreground hover:text-foreground"
      >
        <ChevronLeft className="size-4" aria-hidden /> Projects
      </Link>
      <PageHeader
        title={project.name}
        label={<TestDataLabel />}
        description={project.description ?? undefined}
        actions={
          project.live_enabled_at ? <Badge>Live enabled</Badge> : <Badge>Sandbox only</Badge>
        }
      />
      <div className="grid gap-6">
        <Card>
          <CardHeader title="Details" />
          <CardBody>
            <dl className="grid gap-4 sm:grid-cols-3">
              <div>
                <dt className="text-caption text-muted-foreground">Project ID</dt>
                <dd className="mt-0.5 font-mono text-code break-all">{project.id}</dd>
              </div>
              <div>
                <dt className="text-caption text-muted-foreground">Slug</dt>
                <dd className="mt-0.5 font-mono text-code">{project.slug}</dd>
              </div>
              <div>
                <dt className="text-caption text-muted-foreground">Created</dt>
                <dd className="mt-0.5 text-ui">{formatDate(project.created_at)}</dd>
              </div>
            </dl>
          </CardBody>
        </Card>
        <ApiKeysPanel projectId={project.id} liveEnabled={Boolean(project.live_enabled_at)} />
      </div>
    </>
  );
}
