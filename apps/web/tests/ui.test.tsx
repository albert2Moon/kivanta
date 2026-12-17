import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { DataTable } from "@/components/kivanta/data-table";
import { KpiPending, KpiRow } from "@/components/kivanta/kpi-row";
import { StateLabel, sentenceCase } from "@/components/kivanta/status-text";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Button } from "@/components/ui/button";

describe("kivanta ui building blocks", () => {
  it("renders KPI figures in one row and a single pending line", () => {
    render(
      <>
        <KpiRow items={[{ label: "Projects", value: 2 }]} />
        <KpiPending>Payment figures appear once collections are live.</KpiPending>
      </>,
    );
    expect(screen.getByText("Projects")).toBeInTheDocument();
    expect(screen.getByText("2")).toBeInTheDocument();
    expect(
      screen.getByText("Payment figures appear once collections are live."),
    ).toBeInTheDocument();
  });

  it("renders states in sentence case, never raw API values", () => {
    expect(sentenceCase("in_progress")).toBe("In progress");
    render(<StateLabel state="active" />);
    expect(screen.getByText("Active")).toBeInTheDocument();
  });

  it("labels test data", () => {
    render(<TestDataLabel />);
    expect(screen.getByText("Test data")).toBeInTheDocument();
  });

  it("disables buttons", () => {
    render(<Button disabled>Save</Button>);
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  });

  it("sorts, filters and shows an empty state", async () => {
    const columns = [{ accessorKey: "name", header: "Name" }];
    const { rerender } = render(
      <DataTable
        columns={columns}
        data={[{ name: "Nexora" }, { name: "Akili" }]}
        filterPlaceholder="Search"
      />,
    );
    const rows = () =>
      screen
        .getAllByRole("row")
        .slice(1)
        .map((r) => r.textContent);
    expect(rows()).toEqual(["Nexora", "Akili"]);
    await userEvent.click(screen.getByRole("button", { name: /name/i }));
    expect(rows()).toEqual(["Akili", "Nexora"]);
    await userEvent.type(screen.getByRole("textbox", { name: "Search" }), "nex");
    expect(rows()).toEqual(["Nexora"]);
    rerender(<DataTable columns={columns} data={[]} empty={<p>No projects yet</p>} />);
    expect(screen.getByText("No projects yet")).toBeInTheDocument();
  });
});

describe("cn", () => {
  it("keeps text colours next to the custom type scale", async () => {
    const { cn } = await import("@/lib/utils");
    expect(cn("text-primary-foreground", "text-ui")).toBe("text-primary-foreground text-ui");
    expect(cn("text-caption", "text-ui")).toBe("text-ui");
    expect(cn("text-muted-foreground", "text-foreground")).toBe("text-foreground");
  });
});
