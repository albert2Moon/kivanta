import { render, screen } from "@testing-library/react";

import { Badge, Button, EmptyState, Field, Input, StatRow, TestDataLabel, cn } from "./index";

describe("ui components", () => {
  it("merges conflicting tailwind classes", () => {
    expect(cn("px-2", "px-4")).toBe("px-4");
  });

  it("disables a loading button and marks it busy", () => {
    render(<Button loading>Save</Button>);
    const button = screen.getByRole("button", { name: /save/i });
    expect(button).toBeDisabled();
    expect(button).toHaveAttribute("aria-busy", "true");
  });

  it("renders an em dash and reason for unavailable stats instead of a number", () => {
    render(
      <StatRow
        items={[
          { label: "Collected today", value: null, unavailableReason: "Payments are not live yet" },
          { label: "Projects", value: 2 },
        ]}
      />,
    );
    expect(screen.getByText("—")).toBeInTheDocument();
    expect(screen.getByText("Payments are not live yet")).toBeInTheDocument();
    expect(screen.getByText("2")).toBeInTheDocument();
  });

  it("wires field errors as alerts", () => {
    render(
      <Field label="Email" htmlFor="email" error="Required">
        <Input id="email" aria-invalid />
      </Field>,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("Required");
    expect(screen.getByLabelText("Email")).toHaveAttribute("aria-invalid", "true");
  });

  it("renders badges and empty states", () => {
    render(
      <>
        <Badge>Active</Badge>
        <TestDataLabel />
        <EmptyState title="No projects yet" description="Create one to get started." />
      </>,
    );
    expect(screen.getByText("Active")).toBeInTheDocument();
    expect(screen.getByText("Test data")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "No projects yet" })).toBeInTheDocument();
  });
});
