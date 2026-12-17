import { PageHeader } from "@/components/kivanta/page-header";
import { ProjectsControl } from "@/features/admin/control-views";
import { getSession } from "@/lib/api/server";

export default async function AdminProjectsPage() {
  const session = await getSession();
  return (
    <>
      <PageHeader
        title="Projects"
        description="Every project across organisations. Approve live access once an organisation is verified; revoking it stops live keys immediately."
      />
      <ProjectsControl
        canManage={session?.platform.permissions.includes("platform.organizations.manage") ?? false}
      />
    </>
  );
}
