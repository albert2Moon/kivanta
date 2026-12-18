"use client";

import {
  type ColumnDef,
  type SortingState,
  flexRender,
  getCoreRowModel,
  getFilteredRowModel,
  getPaginationRowModel,
  getSortedRowModel,
  useReactTable,
} from "@tanstack/react-table";
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  ChevronLeft,
  ChevronRight,
  ChevronsLeft,
  ChevronsRight,
  Search,
} from "lucide-react";
import { useEffect, useState } from "react";

import { OptionSelect } from "@/components/kivanta/option-select";

import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { cn } from "@/lib/utils";

export type Density = "compact" | "comfortable";

/** Column meta: right-align numeric columns (design system). */
declare module "@tanstack/react-table" {
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  interface ColumnMeta<TData, TValue> {
    numeric?: boolean;
  }
}

/** Rows-per-page choices offered under every table. */
export const PAGE_SIZES = [10, 25, 50, 100] as const;

/**
 * Paging done by the API (see `useCursorPages`): the table shows one page of
 * rows it was given and asks for the next or previous one.
 */
export interface ServerPaging {
  /** 0-based. */
  pageIndex: number;
  pageSize: number;
  hasNextPage: boolean;
  /** A page is loading: the buttons wait. */
  isFetching?: boolean;
  onFirst: () => void;
  onPrevious: () => void;
  onNext: () => void;
  onPageSizeChange: (size: number) => void;
}

/**
 * shadcn data-table pattern on TanStack Table: sorting, text filtering and
 * pagination. `density`: 44px rows (developer, Control) or 52px (business).
 *
 * Without `server`, all rows are given and the table pages through them
 * itself. With `server`, `data` is one page from the API and sorting and the
 * search box apply to that page only.
 */
export function DataTable<T>({
  columns,
  data,
  density = "compact",
  filterPlaceholder,
  pageSize = 10,
  empty,
  server,
}: {
  columns: ColumnDef<T, unknown>[];
  data: T[];
  density?: Density;
  /** When set, shows a search box that filters across all columns. */
  filterPlaceholder?: string;
  pageSize?: number;
  /** Rendered instead of the table when there are no rows at all. */
  empty?: React.ReactNode;
  server?: ServerPaging;
}) {
  const [sorting, setSorting] = useState<SortingState>([]);
  const [globalFilter, setGlobalFilter] = useState("");
  // TanStack Table returns non-memoisable functions; the React compiler must skip this hook.
  // eslint-disable-next-line react-hooks/incompatible-library
  const table = useReactTable({
    data,
    columns,
    state: server
      ? {
          sorting,
          globalFilter,
          pagination: { pageIndex: 0, pageSize: Math.max(data.length, 1) },
        }
      : { sorting, globalFilter },
    onSortingChange: setSorting,
    onGlobalFilterChange: setGlobalFilter,
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getFilteredRowModel: getFilteredRowModel(),
    ...(server ? { manualPagination: true } : { getPaginationRowModel: getPaginationRowModel() }),
    initialState: { pagination: { pageSize } },
  });
  // A new search starts from the first page.
  useEffect(() => {
    if (!server) table.setPageIndex(0);
  }, [globalFilter, server, table]);

  if (data.length === 0 && empty && !(server && server.pageIndex > 0)) return <>{empty}</>;

  const rowHeight = density === "compact" ? "h-11" : "h-13";
  const pageCount = table.getPageCount();
  return (
    <div className="grid gap-3">
      {filterPlaceholder ? (
        <InputGroup className="max-w-xs">
          <InputGroupAddon>
            <Search aria-hidden />
          </InputGroupAddon>
          <InputGroupInput
            aria-label={filterPlaceholder}
            placeholder={filterPlaceholder}
            value={globalFilter}
            onChange={(e) => setGlobalFilter(e.target.value)}
          />
        </InputGroup>
      ) : null}
      <div className="overflow-hidden rounded-xl border border-border bg-card">
        <Table>
          <TableHeader className="bg-muted/50">
            {table.getHeaderGroups().map((group) => (
              <TableRow key={group.id} className="hover:bg-transparent">
                {group.headers.map((header) => {
                  const numeric = header.column.columnDef.meta?.numeric;
                  const sorted = header.column.getIsSorted();
                  return (
                    <TableHead
                      key={header.id}
                      className={cn(
                        "h-10 px-4 text-caption font-medium text-muted-foreground",
                        numeric && "text-right",
                      )}
                    >
                      {header.isPlaceholder ? null : header.column.getCanSort() ? (
                        <button
                          type="button"
                          onClick={header.column.getToggleSortingHandler()}
                          className={cn(
                            "inline-flex items-center gap-1 rounded-md hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
                            numeric && "flex-row-reverse",
                          )}
                        >
                          {flexRender(header.column.columnDef.header, header.getContext())}
                          {sorted === "asc" ? (
                            <ArrowUp className="size-3.5" aria-label="sorted ascending" />
                          ) : sorted === "desc" ? (
                            <ArrowDown className="size-3.5" aria-label="sorted descending" />
                          ) : (
                            <ArrowUpDown className="size-3.5 opacity-50" aria-hidden />
                          )}
                        </button>
                      ) : (
                        flexRender(header.column.columnDef.header, header.getContext())
                      )}
                    </TableHead>
                  );
                })}
              </TableRow>
            ))}
          </TableHeader>
          <TableBody>
            {table.getRowModel().rows.length === 0 ? (
              <TableRow>
                <TableCell
                  colSpan={columns.length}
                  className="h-24 text-center text-muted-foreground"
                >
                  No matching rows.
                </TableCell>
              </TableRow>
            ) : (
              table.getRowModel().rows.map((row) => (
                <TableRow key={row.id} className={rowHeight}>
                  {row.getVisibleCells().map((cell) => (
                    <TableCell
                      key={cell.id}
                      className={cn(
                        "px-4",
                        cell.column.columnDef.meta?.numeric && "amount text-right",
                      )}
                    >
                      {flexRender(cell.column.columnDef.cell, cell.getContext())}
                    </TableCell>
                  ))}
                </TableRow>
              ))
            )}
          </TableBody>
        </Table>
      </div>
      {server ? (
        <Pager
          summary={`Page ${server.pageIndex + 1}`}
          pageSize={server.pageSize}
          onPageSizeChange={server.onPageSizeChange}
          busy={server.isFetching}
          first={{ onClick: server.onFirst, disabled: server.pageIndex === 0 }}
          previous={{ onClick: server.onPrevious, disabled: server.pageIndex === 0 }}
          next={{ onClick: server.onNext, disabled: !server.hasNextPage }}
          show={server.pageIndex > 0 || server.hasNextPage || data.length > PAGE_SIZES[0]}
        />
      ) : (
        <Pager
          summary={(() => {
            const total = table.getFilteredRowModel().rows.length;
            const { pageIndex, pageSize: size } = table.getState().pagination;
            const from = total === 0 ? 0 : pageIndex * size + 1;
            const to = Math.min(total, (pageIndex + 1) * size);
            return `${from.toLocaleString("en-UG")}–${to.toLocaleString("en-UG")} of ${total.toLocaleString("en-UG")}`;
          })()}
          pageSize={table.getState().pagination.pageSize}
          onPageSizeChange={(size) => table.setPageSize(size)}
          first={{ onClick: () => table.firstPage(), disabled: !table.getCanPreviousPage() }}
          previous={{ onClick: () => table.previousPage(), disabled: !table.getCanPreviousPage() }}
          next={{ onClick: () => table.nextPage(), disabled: !table.getCanNextPage() }}
          last={{ onClick: () => table.lastPage(), disabled: !table.getCanNextPage() }}
          show={pageCount > 1 || table.getFilteredRowModel().rows.length > PAGE_SIZES[0]}
        />
      )}
    </div>
  );
}

type PagerButton = { onClick: () => void; disabled: boolean };

function Pager({
  summary,
  pageSize,
  onPageSizeChange,
  first,
  previous,
  next,
  last,
  busy,
  show,
}: {
  summary: string;
  pageSize: number;
  onPageSizeChange: (size: number) => void;
  first: PagerButton;
  previous: PagerButton;
  next: PagerButton;
  last?: PagerButton;
  busy?: boolean;
  show: boolean;
}) {
  if (!show) return null;
  const sizes: number[] = [...PAGE_SIZES];
  if (!sizes.includes(pageSize)) sizes.push(pageSize);
  const button = (b: PagerButton, label: string, icon: React.ReactNode) => (
    <Button
      variant="outline"
      size="icon-sm"
      onClick={b.onClick}
      disabled={b.disabled || busy}
      aria-label={label}
      title={label}
    >
      {icon}
    </Button>
  );
  return (
    <nav
      aria-label="Pages"
      className="flex flex-wrap items-center justify-between gap-3 text-caption text-muted-foreground"
    >
      <div className="flex items-center gap-2">
        <span>Rows per page</span>
        <div className="w-20">
          <OptionSelect
            value={String(pageSize)}
            onValueChange={(v) => onPageSizeChange(Number(v))}
            options={sizes
              .sort((a, b) => a - b)
              .map((n) => ({ value: String(n), label: String(n) }))}
          />
        </div>
      </div>
      <div className="flex items-center gap-2">
        <span className="amount" aria-live="polite">
          {summary}
        </span>
        {button(first, "First page", <ChevronsLeft />)}
        {button(previous, "Previous page", <ChevronLeft />)}
        {button(next, "Next page", <ChevronRight />)}
        {last ? button(last, "Last page", <ChevronsRight />) : null}
      </div>
    </nav>
  );
}
