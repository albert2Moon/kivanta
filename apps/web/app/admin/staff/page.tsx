import { PageHeader } from "@/components/kivanta/page-header";
import { StaffControl } from "@/features/admin/control-views";
import { getSession } from "@/lib/api/server";

export default async function AdminStaffPage() {
  const session = await getSession();
  return (
    <>
      <PageHeader
        title="Staff"
        description="Kivanta staff and what they can do in Control. You can't remove your own role, and there's always at least one super admin."
      />
      <StaffControl
        currentUserId={session?.user.id ?? ""}
        canManage={session?.platform.permissions.includes("platform.system.manage") ?? false}
      />
    </>
  );
}
