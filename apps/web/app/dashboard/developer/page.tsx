import { unwrap } from "@kivanta/api-client";
import type { Route } from "next";
import Link from "next/link";
import { redirect } from "next/navigation";

import { KpiPending } from "@/components/kivanta/kpi-row";
import { PageHeader } from "@/components/kivanta/page-header";
import { StatusText } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { MfaRecommendation } from "@/features/account/mfa-recommendation";
import { GettingStarted } from "@/features/organizations/getting-started";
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
  const testKeyUsed = keyLists
    .flat()
    .some((k) => k.environment === "sandbox" && Boolean(k.last_used_at));
  const hasTestKey = keyLists.flat().some((k) => !k.revoked_at && k.environment === "sandbox");
  const firstProject = projects.find((p) => p.status === "active");
  const verified = org.verification_status === "verified";

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Overview"
        label={<TestDataLabel />}
        actions={
          <StatusText tone={verified ? "on" : "off"}>
            {verified
              ? "Organisation verified"
              : org.verification_status === "pending"
                ? "Verification in review"
                : "Organisation not verified"}
          </StatusText>
        }
      />
      {session.user.mfa_enabled ? null : (
        <MfaRecommendation accountHref="/dashboard/developer/account" />
      )}
      <div className="grid items-stretch gap-6 xl:grid-cols-[1.25fr_1fr]">
        <GettingStarted
          title="Get ready to accept payments"
          steps={[
            { title: "Create your organisation", done: true },
            {
              title: "Create a project",
              done: Boolean(firstProject),
              action: { label: "Create project", href: "/dashboard/developer/projects" },
            },
            {
              title: "Create a test API key",
              description: "Use it to call the API without moving real money.",
              done: hasTestKey,
              action: {
                label: "Create key",
                href: (firstProject
                  ? `/dashboard/developer/projects/${firstProject.id}`
                  : "/dashboard/developer/projects") as Route,
              },
            },
            {
              title: "Make your first request",
              description: "Check your test key against the API.",
              done: testKeyUsed,
              action: { label: "Open quick start", href: "/dashboard/developer/quickstart" },
            },
            {
              title: "Confirm your email",
              description: "Use the link we emailed you.",
              done: Boolean(session.user.email_verified_at),
              action: { label: "Confirm email", href: "/auth/verify-email" },
            },
            {
              title: "Verify your organisation for live access",
              description: "Upload your documents for review.",
              done: verified,
              action: { label: "Start verification", href: "/dashboard/developer/verification" },
            },
          ]}
        />
        <div className="min-w-0 rounded-xl bg-graphite-900 p-6 text-graphite-100">
          <CodePanelDark />
        </div>
      </div>
      <KpiPending>
        Request metrics appear once request logging is live. Payments are listed under Transactions.
      </KpiPending>
    </div>
  );
}

/** The mockup's dark "first request" panel, using an endpoint that exists today. */
function CodePanelDark() {
  return (
    <div className="grid h-full gap-4">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-heading text-graphite-50">Make your first request</h2>
        <span className="rounded-md border border-graphite-700 px-2 py-0.5 font-mono text-code text-graphite-300">
          GET
        </span>
      </div>
      <pre className="min-w-0 overflow-x-auto font-mono text-code text-graphite-100">
        <code>{`curl "$KIVANTA_API_URL/v1/credentials/introspect" \\
  -H "Authorization: Bearer $KIVANTA_TEST_KEY"`}</code>
      </pre>
      <p className="mt-auto border-t border-graphite-700 pt-4 text-ui text-graphite-300">
        It returns the project and environment your key belongs to.{" "}
        <Link href="/dashboard/developer/quickstart" className="text-graphite-50 underline">
          Read the quick start
        </Link>
        . Then request a test payment with POST /v1/payments.
      </p>
    </div>
  );
}
