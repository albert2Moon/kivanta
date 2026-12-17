import { OrgDashboardLayout } from "@/features/organizations/org-dashboard-layout";

export default function BusinessLayout({ children }: { children: React.ReactNode }) {
  return <OrgDashboardLayout kind="business">{children}</OrgDashboardLayout>;
}
