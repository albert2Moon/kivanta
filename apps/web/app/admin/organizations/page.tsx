import { PageHeader } from "@/components/kivanta/page-header";
import { AdminOrganizationsTable } from "@/features/admin/tables";
import { adminOrganizations } from "@/features/admin/data";

export default async function AdminOrganizationsPage() {
  const organizations = await adminOrganizations();
  return (
    <>
      <PageHeader
        title="Organisations"
        description="The 200 most recent organisations, including ones their owners closed (search “closed” to find them)."
      />
      <AdminOrganizationsTable organizations={organizations} />
    </>
  );
}
