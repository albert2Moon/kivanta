import { OrgDashboardLayout } from "@/features/organizations/org-dashboard-layout";

export default function DeveloperLayout({ children }: { children: React.ReactNode }) {
  return <OrgDashboardLayout kind="developer">{children}</OrgDashboardLayout>;
}
