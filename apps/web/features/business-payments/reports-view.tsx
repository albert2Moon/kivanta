"use client";

import type { DailyReport } from "@kivanta/api-client";
import type { ColumnDef } from "@tanstack/react-table";
import { Download } from "lucide-react";
import { useMemo, useState } from "react";

import { DataTable } from "@/components/kivanta/data-table";
import { KpiRow } from "@/components/kivanta/kpi-row";
import { OptionSelect } from "@/components/kivanta/option-select";
import { PageHeader } from "@/components/kivanta/page-header";
import { TestDataLabel } from "@/components/kivanta/test-mode";
import { Amount } from "@/components/kivanta/transaction-status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useDailyReport } from "@/features/business-payments/queries";
import { useActiveMembership } from "@/features/organizations/org-context";
import { formatDate } from "@/lib/format";

type Day = DailyReport["days"][number];

/** Today's date in Kampala as YYYY-MM-DD. */
function kampalaDate(offsetDays = 0) {
  const d = new Date(Date.now() + offsetDays * 86_400_000);
  return new Intl.DateTimeFormat("en-CA", { timeZone: "Africa/Kampala" }).format(d);
}

export function ReportsView() {
  const { organization } = useActiveMembership();
  const [period, setPeriod] = useState("7");
  const to = kampalaDate();
  const from = kampalaDate(-(Number(period) - 1));
  const report = useDailyReport(organization.id, from, to);
  const test = report.data?.environment === "sandbox";

  const totals = useMemo(() => {
    const days = report.data?.days ?? [];
    const sum = (f: (d: Day) => number) => days.reduce((a, d) => a + f(d), 0);
    const ok = sum((d) => d.succeeded_count);
    const finished = ok + sum((d) => d.failed_count) + sum((d) => d.expired_count);
    return {
      collected: sum((d) => d.collected_minor),
      ok,
      rate: finished ? Math.round((ok / finished) * 100) : null,
    };
  }, [report.data]);

  const columns = useMemo<ColumnDef<Day, unknown>[]>(
    () => [
      { accessorKey: "date", header: "Date", cell: ({ row }) => formatDate(row.original.date) },
      {
        accessorKey: "collected_minor",
        header: "Collected",
        meta: { numeric: true },
        cell: ({ row }) => <Amount value={row.original.collected_minor} />,
      },
      { accessorKey: "succeeded_count", header: "Successful", meta: { numeric: true } },
      { accessorKey: "failed_count", header: "Failed", meta: { numeric: true } },
      { accessorKey: "expired_count", header: "Expired", meta: { numeric: true } },
    ],
    [],
  );

  const csvHref = `/api/proxy/v1/organizations/${organization.id}/reports/transactions.csv?from=${from}&to=${to}`;

  return (
    <div className="grid gap-6">
      <PageHeader
        title="Reports"
        label={test ? <TestDataLabel /> : undefined}
        description="Daily totals in Kampala time. Download every payment in the period as a spreadsheet."
        actions={
          <Button render={<a href={csvHref} download />} nativeButton={false} variant="outline">
            <Download data-icon="inline-start" /> Download CSV
          </Button>
        }
      />
      <div className="w-48">
        <OptionSelect
          id="period"
          value={period}
          onValueChange={setPeriod}
          options={[
            { value: "7", label: "Last 7 days" },
            { value: "30", label: "Last 30 days" },
            { value: "90", label: "Last 90 days" },
          ]}
        />
      </div>
      {report.isPending ? (
        <Skeleton className="h-40" />
      ) : report.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{report.error.message}</AlertDescription>
        </Alert>
      ) : (
        <>
          <KpiRow
            items={[
              { label: "Collected", value: <Amount value={totals.collected} size="display" /> },
              { label: "Successful payments", value: totals.ok },
              {
                label: "Success rate",
                value: totals.rate === null ? "—" : `${totals.rate}%`,
                footnote: "Of finished payments",
              },
            ]}
          />
          <DataTable columns={columns} data={[...report.data.days].reverse()} pageSize={31} />
        </>
      )}
    </div>
  );
}
