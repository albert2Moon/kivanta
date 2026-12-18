import type { Metadata } from "next";

import { RequestLogsView } from "@/features/developer/logs-usage";

export const metadata: Metadata = { title: "Request logs" };

export default function Page() {
  return <RequestLogsView />;
}
