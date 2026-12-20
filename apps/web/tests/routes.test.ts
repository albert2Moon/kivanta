import { existsSync } from "node:fs";
import path from "node:path";

import { navigation } from "@/lib/navigation";

const appDir = path.resolve(import.meta.dirname, "../app");
const pageFor = (href: string) => path.join(appDir, href, "page.tsx");
const marketingPageFor = (href: string) => path.join(appDir, "(marketing)", href, "page.tsx");

describe("routes", () => {
  it("every navigation entry has a page", () => {
    for (const items of Object.values(navigation)) {
      for (const item of items) {
        expect(existsSync(pageFor(item.href)), item.href).toBe(true);
      }
    }
  });

  it("navigation hrefs are unique and live under their section", () => {
    const all = Object.values(navigation)
      .flat()
      .map((i) => i.href);
    expect(new Set(all).size).toBe(all.length);
    expect(navigation.developer.every((i) => i.href.startsWith("/dashboard/developer"))).toBe(true);
    expect(navigation.business.every((i) => i.href.startsWith("/dashboard/business"))).toBe(true);
    expect(navigation.admin.every((i) => i.href.startsWith("/admin"))).toBe(true);
  });

  it("all required public, auth and onboarding routes exist", () => {
    for (const r of [
      "about",
      "payments",
      "developers",
      "notifications",
      "pricing",
      "documentation",
      "contact",
      "privacy",
      "terms",
    ]) {
      expect(existsSync(marketingPageFor(r)), r).toBe(true);
    }
    expect(existsSync(path.join(appDir, "(marketing)", "page.tsx"))).toBe(true);
    // Businesses merged into Payments; next.config.ts redirects the old address.
    expect(existsSync(marketingPageFor("businesses"))).toBe(false);
    for (const r of [
      "auth/login",
      "auth/register",
      "auth/forgot-password",
      "auth/reset-password",
      "auth/verify-email",
      "auth/verify-otp",
      "onboarding",
      "onboarding/account-type",
      "onboarding/developer",
      "onboarding/business",
      "onboarding/organization",
      "onboarding/verification",
      "onboarding/complete",
      "dashboard/developer/projects/[projectId]",
    ]) {
      expect(existsSync(pageFor(r)), r).toBe(true);
    }
  });

  it("planned items describe what is planned", () => {
    for (const item of Object.values(navigation).flat()) {
      if (item.status === "planned") expect(item.planned?.length, item.href).toBeGreaterThan(0);
    }
  });
});
