import { unwrap } from "@kivanta/api-client";
import {
  Badge,
  Card,
  EmptyState,
  PageHeader,
  TBody,
  TD,
  TH,
  THead,
  TR,
  Table,
  TestDataLabel,
} from "@kivanta/ui";
import { KeyRound } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { redirect } from "next/navigation";

import { EnvironmentBadge } from "@/features/organizations/status";
import { getActiveMembership, getSession, serverApi } from "@/lib/api/server";
import { formatDateTime } from "@/lib/format";

export default async function ApiKeysPage() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "developer");
  if (!membership) redirect("/onboarding");

  const api = await serverApi();
  const projects = unwrap(
    await api.GET("/v1/projects", {
      params: { query: { organization_id: membership.organization.id } },
    }),
  );
  const rows = (
    await Promise.all(
      projects.map(async (p) =>
        unwrap(
          await api.GET("/v1/projects/{project_id}/api-keys", {
            params: { path: { project_id: p.id } },
          }),
        ).map((k) => ({ ...k, project: p })),
      ),
    )
  ).flat();

  return (
    <>
      <PageHeader
        title="API keys"
        label={<TestDataLabel />}
        description="All secret keys across your projects. Create and revoke keys from each project's page."
      />
      <Card>
        {rows.length === 0 ? (
          <EmptyState
            icon={<KeyRound />}
            title="No API keys yet"
            description="Open a project to create its first sandbox key."
          />
        ) : (
          <Table>
            <THead>
              <tr>
                <TH>Name</TH>
                <TH>Project</TH>
                <TH>Key</TH>
                <TH>Environment</TH>
                <TH>Last used</TH>
                <TH>Status</TH>
              </tr>
            </THead>
            <TBody>
              {rows.map((k) => (
                <TR key={k.id}>
                  <TD className="font-medium">{k.name}</TD>
                  <TD>
                    <Link
                      href={`/dashboard/developer/projects/${k.project.id}` as Route}
                      className="hover:text-primary"
                    >
                      {k.project.name}
                    </Link>
                  </TD>
                  <TD>
                    <code className="font-mono text-caption">{k.key_prefix}…</code>
                  </TD>
                  <TD>
                    <EnvironmentBadge environment={k.environment} />
                  </TD>
                  <TD className="text-muted-foreground">
                    {k.last_used_at ? formatDateTime(k.last_used_at) : "Never"}
                  </TD>
                  <TD>{k.revoked_at ? <Badge>Revoked</Badge> : <Badge>Active</Badge>}</TD>
                </TR>
              ))}
            </TBody>
          </Table>
        )}
      </Card>
    </>
  );
}
