import type { Metadata } from "next";

import { CreditsView } from "@/features/notifications/credits-view";

export const metadata: Metadata = { title: "Credits" };

export default function Page() {
  return (
    <CreditsView
      title="Credits"
      description="Organisation-owned SMS and email credits, shared by your projects unless you set some aside for one. Buy a bundle with MTN Mobile Money or Airtel Money."
      showProjects
    />
  );
}
