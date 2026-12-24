"use client";

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useState } from "react";

import type { ServerPaging } from "@/components/kivanta/data-table";

/**
 * One page at a time from a list endpoint that pages with `before` (the
 * `created_at` of the last row seen) and `limit`, newest first.
 *
 * Asks for one row more than the page size, so it knows whether a next page
 * exists without counting. Remembers where each page started, so Previous goes
 * back exactly. Changing `filters` starts again from the newest page. Only the
 * newest page refreshes itself (`refetchInterval`): older pages hold still
 * while you read them.
 */
export function useCursorPages<Row>({
  queryKey,
  filters,
  fetchPage,
  cursorOf = (row) => (row as { created_at: string }).created_at,
  initialPageSize = 25,
  refetchInterval,
  enabled = true,
}: {
  queryKey: readonly unknown[];
  /** Anything that, when changed, should go back to the first page. */
  filters?: unknown;
  fetchPage: (page: { before: string | undefined; limit: number }) => Promise<Row[]>;
  /** The cursor of a row; its `created_at` unless given (required when rows have none). */
  cursorOf?: (row: NoInfer<Row>) => string;
  initialPageSize?: number;
  refetchInterval?: number;
  enabled?: boolean;
}) {
  const filterKey = JSON.stringify(filters ?? null);
  const [state, setState] = useState({
    filterKey,
    pageSize: initialPageSize,
    // starts[i] is the `before` that page i was fetched with.
    starts: [undefined] as (string | undefined)[],
  });
  // New filters: back to the newest page (adjusting state during render).
  if (state.filterKey !== filterKey) {
    setState({ filterKey, pageSize: state.pageSize, starts: [undefined] });
  }
  const pageIndex = state.starts.length - 1;
  const before = state.starts[pageIndex];
  const query = useQuery({
    queryKey: [...queryKey, filterKey, state.pageSize, before ?? "newest"],
    enabled,
    placeholderData: keepPreviousData,
    refetchInterval: pageIndex === 0 ? refetchInterval : undefined,
    queryFn: async () => fetchPage({ before, limit: state.pageSize + 1 }),
  });
  const fetched = query.data ?? [];
  const rows = fetched.slice(0, state.pageSize);
  const hasNextPage = fetched.length > state.pageSize;
  const paging: ServerPaging = {
    pageIndex,
    pageSize: state.pageSize,
    hasNextPage,
    isFetching: query.isPlaceholderData,
    onFirst: () => setState((s) => ({ ...s, starts: [undefined] })),
    onPrevious: () =>
      setState((s) => ({ ...s, starts: s.starts.length > 1 ? s.starts.slice(0, -1) : s.starts })),
    onNext: () => {
      const last = rows[rows.length - 1];
      if (!hasNextPage || !last) return;
      setState((s) => ({ ...s, starts: [...s.starts, cursorOf(last)] }));
    },
    onPageSizeChange: (pageSize) => setState((s) => ({ ...s, pageSize, starts: [undefined] })),
  };
  return {
    rows,
    paging,
    isPending: query.isPending,
    isError: query.isError,
    /** Set whenever `isError` is. */
    error: query.error as Error,
    refetch: query.refetch,
  };
}
