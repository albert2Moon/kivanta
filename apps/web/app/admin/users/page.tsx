import { PageHeader } from "@/components/kivanta/page-header";
import { AdminUsersTable } from "@/features/admin/tables";
import { adminUsers } from "@/features/admin/data";

export default async function AdminUsersPage() {
  const users = await adminUsers();
  return (
    <>
      <PageHeader
        title="Users"
        description="The 200 most recent accounts. Account actions come next."
      />
      <AdminUsersTable users={users} />
    </>
  );
}
