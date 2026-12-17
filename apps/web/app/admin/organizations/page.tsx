import { PageHeader } from "@/components/kivanta/page-header";
import { AdminOrganizationsTable } from "@/features/admin/tables";
import { adminOrganizations } from "@/features/admin/data";

export default async function AdminOrganizationsPage() {
  const organizations = await adminOrganizations();
  return (
    <>
      <PageHeader
        title="Organisations"
        description="The 200 most recent organisations. Verification review and suspension come next."
      />
      <AdminOrganizationsTable organizations={organizations} />
    </>
  );
}
