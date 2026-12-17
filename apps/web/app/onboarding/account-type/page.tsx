import type { Metadata } from "next";

import { AccountTypeChooser } from "@/features/onboarding/account-type-chooser";

export const metadata: Metadata = { title: "Choose account type" };

export default function AccountTypePage() {
  return <AccountTypeChooser />;
}
