import { notFound } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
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
    <div className="grid gap-8">
      <PageHeader
        title={project.name}
        label={<TestDataLabel />}
        description={project.description ?? undefined}
        actions={
          <Badge variant="outline">
            {project.live_enabled_at ? "Live enabled" : "Sandbox only"}
          </Badge>
        }
      />
      <Card>
        <CardHeader>
          <CardTitle>Details</CardTitle>
        </CardHeader>
        <CardContent>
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
        </CardContent>
      </Card>
      <ApiKeysPanel projectId={project.id} liveEnabled={Boolean(project.live_enabled_at)} />
    </div>
  );
}
