"use client";

import { EmptyState } from "@kivanta/ui";
import { LineChart as LineChartIcon } from "lucide-react";
import {
  CartesianGrid,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";

export interface TimeSeriesPoint {
  /** ISO date (UTC). */
  date: string;
  value: number;
  /** Optional comparison period value (rendered in chart-2). */
  previous?: number;
}

/**
 * Design system: chart-1 (Nile) for the current period, chart-2 (graphite) for
 * comparison; solid lines, no gradient fills. With no data it renders an empty
 * state — never placeholder series.
 */
export function TimeSeriesChart({
  data,
  emptyTitle,
  emptyDescription,
  valueFormatter = (v: number) => v.toLocaleString("en-UG"),
  height = 240,
}: {
  data: TimeSeriesPoint[];
  emptyTitle: string;
  emptyDescription?: string;
  valueFormatter?: (value: number) => string;
  height?: number;
}) {
  if (data.length === 0) {
    return (
      <EmptyState icon={<LineChartIcon />} title={emptyTitle} description={emptyDescription} />
    );
  }
  const hasComparison = data.some((d) => d.previous !== undefined);
  return (
    <div style={{ height }} className="amount w-full text-caption">
      <ResponsiveContainer>
        <LineChart data={data} margin={{ top: 8, right: 8, bottom: 0, left: 0 }}>
          <CartesianGrid vertical={false} stroke="var(--border)" />
          <XAxis
            dataKey="date"
            tickLine={false}
            axisLine={false}
            stroke="var(--muted-foreground)"
          />
          <YAxis
            tickLine={false}
            axisLine={false}
            width={56}
            stroke="var(--muted-foreground)"
            tickFormatter={valueFormatter}
          />
          <Tooltip
            formatter={(v) => valueFormatter(Number(v))}
            contentStyle={{
              background: "var(--popover)",
              border: "1px solid var(--border)",
              borderRadius: "var(--radius-lg)",
            }}
          />
          {hasComparison ? (
            <Line
              type="monotone"
              dataKey="previous"
              stroke="var(--chart-2)"
              strokeWidth={1.5}
              dot={false}
            />
          ) : null}
          <Line
            type="monotone"
            dataKey="value"
            stroke="var(--chart-1)"
            strokeWidth={2}
            dot={false}
          />
        </LineChart>
      </ResponsiveContainer>
    </div>
  );
}
