import { PageHeader } from "@/components/kivanta/page-header";
import { AdminUsersTable } from "@/features/admin/tables";

export default function AdminUsersPage() {
  return (
    <>
      <PageHeader
        title="Users"
        description="Every account, newest first. Search by name, email or user ID."
      />
      <AdminUsersTable />
    </>
  );
}
