import type { Metadata } from "next";

import { UsageView } from "@/features/developer/logs-usage";

export const metadata: Metadata = { title: "Usage" };

export default function Page() {
  return <UsageView />;
}
