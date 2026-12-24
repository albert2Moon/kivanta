import { PageHeader } from "@/components/kivanta/page-header";
import { AdminOrganizationsTable } from "@/features/admin/tables";

export default function AdminOrganizationsPage() {
  return (
    <>
      <PageHeader
        title="Organisations"
        description="Every organisation, newest first, including ones their owners closed. Search by name, an owner's email or the organisation ID."
      />
      <AdminOrganizationsTable />
    </>
  );
}
