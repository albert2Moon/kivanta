import type { Route } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";

import { PageHeader } from "@/components/kivanta/page-header";
import { StateLabel } from "@/components/kivanta/status-text";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { SignOutEverywhere, SuspensionControl } from "@/features/admin/suspension-control";
import { getSession, serverApi } from "@/lib/api/server";
import { formatDate, formatDateTimeEat, roleLabel } from "@/lib/format";

export default async function AdminUserPage({ params }: { params: Promise<{ userId: string }> }) {
  const { userId } = await params;
  const session = await getSession();
  const canManage = session?.platform.permissions.includes("platform.users.manage") ?? false;
  const api = await serverApi();
  const { data, response } = await api.GET("/v1/admin/users/{user_id}", {
    params: { path: { user_id: userId } },
  });
  if (response.status === 404 || !data) notFound();
  const d = data.data;
  const u = d.user;
  const isSelf = session?.user.id === u.id;

  return (
    <div className="grid gap-6">
      <Link
        href={"/admin/users" as Route}
        className="text-ui text-muted-foreground hover:text-foreground"
      >
        ← Users
      </Link>
      <PageHeader
        title={u.full_name}
        label={<StateLabel state={u.status} />}
        description={u.email}
        actions={
          canManage && !isSelf ? (
            <>
              <SignOutEverywhere userId={u.id} name={u.full_name} sessions={d.active_sessions} />
              <SuspensionControl
                endpoint={`/v1/admin/users/${u.id}/suspension`}
                suspended={u.status === "suspended"}
                name={u.full_name}
                consequence="They're signed out everywhere and can't sign in until you restore the account."
              />
            </>
          ) : null
        }
      />
      {u.status === "suspended" ? (
        <Alert variant="destructive">
          <AlertTitle>Suspended {formatDateTimeEat(d.suspended_at)}</AlertTitle>
          <AlertDescription>{d.suspension_reason}</AlertDescription>
        </Alert>
      ) : null}
      <Card>
        <CardHeader>
          <CardTitle>Account</CardTitle>
        </CardHeader>
        <CardContent>
          <dl className="grid gap-x-8 gap-y-4 sm:grid-cols-2 lg:grid-cols-4">
            <Detail label="Joined" value={formatDate(u.created_at)} />
            <Detail label="Last sign-in" value={formatDateTimeEat(u.last_login_at)} />
            <Detail
              label="Email confirmed"
              value={u.email_verified_at ? formatDate(u.email_verified_at) : "Not yet"}
            />
            <Detail label="Active sessions" value={String(d.active_sessions)} />
            <Detail label="Phone" value={u.phone ?? "—"} />
            <Detail
              label="Staff roles"
              value={d.platform_roles.length ? d.platform_roles.map(roleLabel).join(", ") : "None"}
            />
          </dl>
        </CardContent>
      </Card>
      <section className="grid gap-3">
        <h2 className="text-heading">Organisations</h2>
        {d.memberships.length === 0 ? (
          <p className="text-ui text-muted-foreground">Not a member of any organisation yet.</p>
        ) : (
          <div className="overflow-hidden rounded-xl border border-border bg-card">
            <Table>
              <TableHeader className="bg-muted/50">
                <TableRow>
                  <TableHead className="px-4 text-caption font-medium text-muted-foreground">
                    Organisation
                  </TableHead>
                  <TableHead className="px-4 text-caption font-medium text-muted-foreground">
                    Type
                  </TableHead>
                  <TableHead className="px-4 text-caption font-medium text-muted-foreground">
                    Role
                  </TableHead>
                  <TableHead className="px-4 text-caption font-medium text-muted-foreground">
                    Membership
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {d.memberships.map((m) => (
                  <TableRow key={m.organization_id} className="h-11">
                    <TableCell className="px-4">
                      <Link
                        href={`/admin/organizations/${m.organization_id}` as Route}
                        className="font-medium hover:text-primary hover:underline"
                      >
                        {m.organization_name}
                      </Link>
                    </TableCell>
                    <TableCell className="px-4">
                      {m.organization_kind === "business" ? "Business" : "Developer"}
                    </TableCell>
                    <TableCell className="px-4">{roleLabel(m.role)}</TableCell>
                    <TableCell className="px-4">
                      {m.organization_closed ? (
                        <StateLabel state="closed" />
                      ) : m.status === "active" ? (
                        <StateLabel state="active" />
                      ) : (
                        <Badge variant="outline">{roleLabel(m.status)}</Badge>
                      )}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        )}
      </section>
    </div>
  );
}

function Detail({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0">
      <dt className="text-caption text-muted-foreground">{label}</dt>
      <dd className="amount mt-0.5 text-ui break-words">{value}</dd>
    </div>
  );
}
