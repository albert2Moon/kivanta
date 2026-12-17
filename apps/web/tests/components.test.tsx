import { render, screen } from "@testing-library/react";

import { Amount, TransactionStatusBadge } from "@/components/kivanta/transaction-status-badge";
import { EnvironmentBadge, VerificationBadge } from "@/features/organizations/status";

describe("domain components", () => {
  it("renders UGX without decimals and the currency separately", () => {
    render(<Amount value={1250000} />);
    expect(screen.getByText("UGX")).toBeInTheDocument();
    expect(screen.getByText("1,250,000")).toBeInTheDocument();
  });

  it("renders transaction status as a word, never a coloured pill", () => {
    render(<TransactionStatusBadge status="pending" />);
    expect(screen.getByText("Pending")).toBeInTheDocument();
  });

  it("never shows organizations as verified unless they are", () => {
    render(<VerificationBadge status="unverified" />);
    expect(screen.getByText("Unverified")).toBeInTheDocument();
  });

  it("marks sandbox credentials as test data", () => {
    render(<EnvironmentBadge environment="sandbox" />);
    expect(screen.getByText("Test data")).toBeInTheDocument();
  });
});
