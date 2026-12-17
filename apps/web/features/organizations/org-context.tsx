"use client";

import type { MembershipSummary } from "@kivanta/api-client";
import { createContext, useContext } from "react";

const OrgContext = createContext<MembershipSummary | null>(null);

/** Exposes the active membership (as computed by the API) to client components. */
export function OrgProvider({
  membership,
  children,
}: {
  membership: MembershipSummary;
  children: React.ReactNode;
}) {
  return <OrgContext.Provider value={membership}>{children}</OrgContext.Provider>;
}

export function useActiveMembership(): MembershipSummary {
  const value = useContext(OrgContext);
  if (!value) throw new Error("useActiveMembership must be used inside an organization dashboard");
  return value;
}

/** UI hint only: hides controls the API would reject anyway. */
export function useCan(permission: string): boolean {
  return useActiveMembership().permissions.includes(permission);
}
