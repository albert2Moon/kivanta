"use client";

import { createContext, useContext } from "react";

interface Staff {
  userId: string;
  permissions: readonly string[];
}

const StaffContext = createContext<Staff | null>(null);

/** The signed-in staff member in Control. Only hides buttons; the API decides access. */
export function StaffProvider({ value, children }: { value: Staff; children: React.ReactNode }) {
  return <StaffContext.Provider value={value}>{children}</StaffContext.Provider>;
}

export function useStaff() {
  const staff = useContext(StaffContext);
  return {
    userId: staff?.userId ?? "",
    can: (permission: string) => staff?.permissions.includes(permission) ?? false,
  };
}
