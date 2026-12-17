import { Badge, Card, EmptyState, PageHeader, TBody, TD, TH, THead, TR, Table } from "@kivanta/ui";
import { Users } from "lucide-react";

import { adminUsers } from "@/features/organizations/admin-data";
import { formatDate, formatDateTime } from "@/lib/format";

export default async function AdminUsersPage() {
  const users = await adminUsers();
  return (
    <>
      <PageHeader
        title="Users"
        description="Most recent 200 accounts. Search and account actions will follow."
      />
      <Card>
        {users.length === 0 ? (
          <EmptyState icon={<Users />} title="No users" />
        ) : (
          <Table>
            <THead>
              <tr>
                <TH>Name</TH>
                <TH>Email</TH>
                <TH>Status</TH>
                <TH>Email verified</TH>
                <TH>Last sign-in</TH>
                <TH>Joined</TH>
              </tr>
            </THead>
            <TBody>
              {users.map((u) => (
                <TR key={u.id}>
                  <TD className="font-medium">{u.full_name}</TD>
                  <TD className="text-muted-foreground">{u.email}</TD>
                  <TD>
                    <Badge tone={u.status === "active" ? "neutral" : "destructive"}>
                      {u.status}
                    </Badge>
                  </TD>
                  <TD>{u.email_verified_at ? "Yes" : "No"}</TD>
                  <TD className="text-muted-foreground">{formatDateTime(u.last_login_at)}</TD>
                  <TD className="text-muted-foreground">{formatDate(u.created_at)}</TD>
                </TR>
              ))}
            </TBody>
          </Table>
        )}
      </Card>
    </>
  );
}
