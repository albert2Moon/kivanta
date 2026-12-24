import { stepFor, stepForField, schemaFor, steps } from "@/features/onboarding/steps";
import { displayEmail, formatDate, roleLabel } from "@/lib/format";
import { safeNextPath } from "@/lib/http";
import { visibleItems } from "@/lib/navigation";
import { formatUgPhone } from "@/lib/phone";

describe("helpers", () => {
  it("only allows same-site relative redirects", () => {
    expect(safeNextPath("/dashboard/developer")).toBe("/dashboard/developer");
    expect(safeNextPath("https://evil.example")).toBe("/onboarding");
    expect(safeNextPath("//evil.example")).toBe("/onboarding");
    expect(safeNextPath("/\\evil.example")).toBe("/onboarding");
    expect(safeNextPath(null)).toBe("/onboarding");
  });

  it("formats Ugandan phone numbers", () => {
    expect(formatUgPhone("0772418093")).toBe("+256 772 418 093");
    expect(formatUgPhone("+256772418093")).toBe("+256 772 418 093");
    expect(formatUgPhone("256 772 418 093")).toBe("+256 772 418 093");
    expect(formatUgPhone("0412000000")).toBeNull();
    expect(formatUgPhone("+254712345678")).toBeNull();
  });

  it("labels roles and dates", () => {
    expect(roleLabel("org_owner")).toBe("Owner");
    expect(roleLabel("platform_super_admin")).toBe("Super admin");
    expect(formatDate(null)).toBe("—");
    expect(formatDate("2026-12-17T10:00:00Z")).toBe("17 Dec 2026");
  });

  it("hides navigation the role cannot use (UI hint only)", () => {
    const viewer = visibleItems("developer", ["projects.read", "organization.read"]).map(
      (i) => i.label,
    );
    expect(viewer).toContain("Projects");
    expect(viewer).not.toContain("API keys");
  });

  it("onboarding steps and validation", () => {
    expect(stepFor("developer", "organization").href).toBe("/onboarding/organization");
    expect(stepFor("business", "unknown").key).toBe("profile");
    expect(stepForField("business", "data.business_email")?.key).toBe("organization");
    const schema = schemaFor(steps.business[1]!.fields);
    expect(
      schema.safeParse({
        business_email: "nope",
        business_phone: "0772418093",
        address: "Kampala",
        representative_name: "Jo",
      }).success,
    ).toBe(false);
  });
});

describe("unwrap", () => {
  it("returns the data, treats an empty success (204) as done, and throws on errors", async () => {
    const { ApiRequestError, unwrap } = await import("@kivanta/api-client");
    expect(unwrap({ data: { data: 7 }, response: new Response(null, { status: 200 }) })).toBe(7);
    expect(unwrap({ response: new Response(null, { status: 204 }) })).toBeUndefined();
    expect(() =>
      unwrap({
        error: { error: { code: "conflict", message: "taken" } },
        response: new Response(null, { status: 409 }),
      }),
    ).toThrow(ApiRequestError);
  });
});

describe("displayEmail", () => {
  it("hides the placeholder address of a closed account", () => {
    expect(displayEmail("ann@example.com")).toBe("ann@example.com");
    expect(displayEmail("closed-1@closed.kivanta.invalid")).toBe("—");
  });
});
