"use client";

import { LineChart as LineChartIcon } from "lucide-react";
import { CartesianGrid, Line, LineChart, XAxis, YAxis } from "recharts";

import {
  type ChartConfig,
  ChartContainer,
  ChartTooltip,
  ChartTooltipContent,
} from "@/components/ui/chart";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty";

export interface TimeSeriesPoint {
  /** Display label for the x axis (e.g. "12 Dec"). */
  date: string;
  value: number;
  /** Comparison period value, drawn in chart-2. */
  previous?: number;
}

/**
 * shadcn `chart` (Recharts) adapted to the design system: one solid chart-1 line
 * for the current period, chart-2 for comparison, no area fill. Empty data
 * renders an empty state, never placeholder series.
 */
export function TimeSeriesChart({
  data,
  label = "Current period",
  previousLabel = "Previous period",
  emptyTitle,
  emptyDescription,
  valueFormatter = (v: number) =>
    new Intl.NumberFormat("en-UG", { notation: "compact", maximumFractionDigits: 2 }).format(v),
  height = 240,
}: {
  data: TimeSeriesPoint[];
  label?: string;
  previousLabel?: string;
  emptyTitle: string;
  emptyDescription?: string;
  valueFormatter?: (value: number) => string;
  height?: number;
}) {
  if (data.length === 0) {
    return (
      <Empty>
        <EmptyHeader>
          <EmptyMedia variant="icon">
            <LineChartIcon />
          </EmptyMedia>
          <EmptyTitle>{emptyTitle}</EmptyTitle>
          {emptyDescription ? <EmptyDescription>{emptyDescription}</EmptyDescription> : null}
        </EmptyHeader>
      </Empty>
    );
  }
  const config = {
    value: { label, color: "var(--chart-1)" },
    previous: { label: previousLabel, color: "var(--chart-2)" },
  } satisfies ChartConfig;
  const hasComparison = data.some((d) => d.previous !== undefined);
  return (
    <ChartContainer config={config} className="amount w-full" style={{ height }}>
      <LineChart data={data} margin={{ top: 8, right: 8, bottom: 0, left: 0 }}>
        <CartesianGrid vertical={false} />
        <XAxis dataKey="date" tickLine={false} axisLine={false} tickMargin={8} />
        <YAxis tickLine={false} axisLine={false} width={56} tickFormatter={valueFormatter} />
        <ChartTooltip content={<ChartTooltipContent />} />
        {hasComparison ? (
          <Line
            dataKey="previous"
            type="monotone"
            stroke="var(--color-previous)"
            strokeWidth={1.5}
            dot={false}
          />
        ) : null}
        <Line
          dataKey="value"
          type="monotone"
          stroke="var(--color-value)"
          strokeWidth={2}
          dot={false}
        />
      </LineChart>
    </ChartContainer>
  );
}
