import type { Metadata } from "next";

import { CreditsView } from "@/features/notifications/credits-view";

export const metadata: Metadata = { title: "SMS and email bundles" };

export default function Page() {
  return (
    <CreditsView
      title="SMS and email bundles"
      description="Credits for messaging your customers. Buy a bundle with MTN Mobile Money or Airtel Money; each SMS segment or email uses one credit."
    />
  );
}
