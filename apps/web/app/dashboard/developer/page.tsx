import { unwrap } from "@kivanta/api-client";
import {
  Card,
  CardBody,
  CardHeader,
  PageHeader,
  StatRow,
  TestDataLabel,
  buttonVariants,
} from "@kivanta/ui";
import { CheckCircle2, Circle } from "lucide-react";
import type { Route } from "next";
import Link from "next/link";
import { redirect } from "next/navigation";

import { TimeSeriesChart } from "@/components/charts/time-series-chart";
import { VerificationBadge } from "@/features/organizations/status";
import { getActiveMembership, getSession, serverApi } from "@/lib/api/server";

export default async function DeveloperOverview() {
  const session = await getSession();
  if (!session) redirect("/auth/login");
  const membership = await getActiveMembership(session, "developer");
  if (!membership) redirect("/onboarding");
  const org = membership.organization;

  const api = await serverApi();
  const projects = unwrap(
    await api.GET("/v1/projects", { params: { query: { organization_id: org.id } } }),
  );
  const keyLists = membership.permissions.includes("api_keys.read")
    ? await Promise.all(
        projects.map(async (p) =>
          unwrap(
            await api.GET("/v1/projects/{project_id}/api-keys", {
              params: { path: { project_id: p.id } },
            }),
          ),
        ),
      )
    : [];
  const activeKeys = keyLists.flat().filter((k) => !k.revoked_at);

  const checklist: { done: boolean; label: string; href?: Route }[] = [
    { done: true, label: "Create your developer organization" },
    { done: projects.length > 0, label: "Create a project", href: "/dashboard/developer/projects" },
    {
      done: activeKeys.some((k) => k.environment === "sandbox"),
      label: "Create a sandbox API key",
      href: "/dashboard/developer/projects",
    },
    { done: Boolean(session.user.email_verified_at), label: "Verify your email (available soon)" },
    {
      done: org.verification_status === "verified",
      label: "Verify your organization for live access (available soon)",
    },
  ];

  return (
    <>
      <PageHeader
        title={org.name}
        label={<TestDataLabel />}
        description="Developer organization overview."
        actions={<VerificationBadge status={org.verification_status} />}
      />
      <StatRow
        items={[
          { label: "Projects", value: projects.length },
          {
            label: "Active API keys",
            value: membership.permissions.includes("api_keys.read") ? activeKeys.length : null,
            unavailableReason: "Requires API key access",
          },
          { label: "Success rate", value: null, unavailableReason: "Collections are not live yet" },
          {
            label: "Webhook deliveries",
            value: null,
            unavailableReason: "Webhooks are not live yet",
          },
        ]}
      />
      <div className="mt-6 grid gap-6 lg:grid-cols-[1fr_22rem]">
        <Card>
          <CardHeader
            title="Payment volume"
            description="Successful collections per day, across projects."
          />
          <CardBody>
            <TimeSeriesChart
              data={[]}
              emptyTitle="No payment data"
              emptyDescription="Volume will appear here once collections are live and your projects receive payments."
            />
          </CardBody>
        </Card>
        <Card>
          <CardHeader title="Getting started" />
          <CardBody>
            <ul className="grid gap-3">
              {checklist.map((c) => (
                <li key={c.label} className="flex items-start gap-2.5 text-ui">
                  {c.done ? (
                    <CheckCircle2
                      className="mt-0.5 size-4 shrink-0 text-primary"
                      aria-label="Done"
                    />
                  ) : (
                    <Circle
                      className="mt-0.5 size-4 shrink-0 text-muted-foreground"
                      aria-label="Not done"
                    />
                  )}
                  {c.href && !c.done ? (
                    <Link href={c.href} className="text-primary underline-offset-4 hover:underline">
                      {c.label}
                    </Link>
                  ) : (
                    <span className={c.done ? "text-muted-foreground line-through" : undefined}>
                      {c.label}
                    </span>
                  )}
                </li>
              ))}
            </ul>
            <Link
              href="/documentation"
              className={buttonVariants({
                variant: "outline",
                size: "sm",
                className: "mt-5 w-full",
              })}
            >
              Read the API conventions
            </Link>
          </CardBody>
        </Card>
      </div>
    </>
  );
}
