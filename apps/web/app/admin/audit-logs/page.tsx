import { PageHeader } from "@/components/kivanta/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { AuditLogView } from "@/features/admin/control-views";
import { getSession } from "@/lib/api/server";

export default async function AdminAuditPage() {
  const session = await getSession();
  const allowed = session?.platform.permissions.includes("platform.audit.read") ?? false;
  return (
    <>
      <PageHeader
        title="Audit log"
        description="Every security-relevant action across the platform, newest first. Times are in EAT."
      />
      {allowed ? (
        <AuditLogView />
      ) : (
        <Alert>
          <AlertDescription>Your role doesn&apos;t include the audit log.</AlertDescription>
        </Alert>
      )}
    </>
  );
}
