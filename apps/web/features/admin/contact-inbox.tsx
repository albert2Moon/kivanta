"use client";

import { ApiRequestError, type Schemas, unwrap } from "@kivanta/api-client";
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, ChevronLeft, ChevronRight, Mail, Search } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";

import { OptionSelect } from "@/components/kivanta/option-select";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty";
import { Input } from "@/components/ui/input";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { browserApi } from "@/lib/api/browser";
import { formatDateTimeEat } from "@/lib/format";

type Message = Schemas["ContactRequest"];
type Status = Schemas["ContactStatus"];
type Topic = Message["topic"];

const PAGE_SIZE = 25;

const topicLabels: Record<Topic, string> = {
  getting_started: "Getting started",
  pricing: "Pricing",
  developers: "Developers and the API",
  partnerships: "Partnerships",
  support: "Help with an account",
  other: "Something else",
};

const topicOptions = [
  { value: "", label: "All topics" },
  ...Object.entries(topicLabels).map(([value, label]) => ({ value, label })),
];

function useDebounced<T>(value: T, ms: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setDebounced(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return debounced;
}

export function ContactInbox() {
  const queryClient = useQueryClient();
  const [status, setStatus] = useState<Status>("open");
  const [topic, setTopic] = useState<Topic | "">("");
  const [search, setSearch] = useState("");
  const q = useDebounced(search.trim(), 300);
  const [page, setPage] = useState(1);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [openId, setOpenId] = useState<string | null>(null);

  // Any filter change starts again at page 1 with nothing selected.
  function reset() {
    setPage(1);
    setSelected(new Set());
  }

  const messages = useQuery({
    queryKey: ["admin", "contact-requests", status, topic, q, page],
    queryFn: async () =>
      unwrap(
        await browserApi.GET("/v1/admin/contact-requests", {
          params: {
            query: {
              status,
              topic: topic || undefined,
              q: q || undefined,
              page,
              page_size: PAGE_SIZE,
            },
          },
        }),
      ),
    placeholderData: keepPreviousData,
  });

  const markHandled = useMutation({
    mutationFn: async (ids: string[]) => {
      const result = await browserApi.POST("/v1/admin/contact-requests/mark-handled", {
        body: { ids },
      });
      if (!result.response.ok) throw ApiRequestError.from(result.response.status, result.error);
      return ids.length;
    },
    onSuccess: (count) => {
      toast.success(count === 1 ? "Marked as handled" : `${count} messages marked as handled`);
      setSelected(new Set());
      setOpenId(null);
      queryClient.invalidateQueries({ queryKey: ["admin", "contact-requests"] });
    },
    onError: (e) => toast.error(e.message),
  });

  const data = messages.data;
  const items = data?.items ?? [];
  const openItems = items.filter((m) => !m.handled_at);
  const allSelected = openItems.length > 0 && openItems.every((m) => selected.has(m.id));
  const someSelected = openItems.some((m) => selected.has(m.id));
  const first = data && data.total > 0 ? (data.page - 1) * data.page_size + 1 : 0;
  const last = data ? Math.min(data.page * data.page_size, data.total) : 0;
  const pages = data ? Math.max(1, Math.ceil(data.total / data.page_size)) : 1;
  const current = items.find((m) => m.id === openId) ?? null;

  function toggle(id: string, on: boolean) {
    setSelected((prev) => {
      const next = new Set(prev);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });
  }

  return (
    <div className="grid gap-4">
      <Tabs
        value={status}
        onValueChange={(v) => {
          setStatus(v as Status);
          reset();
        }}
      >
        <TabsList>
          <TabsTrigger value="open">Open{data ? ` (${data.counts.open})` : ""}</TabsTrigger>
          <TabsTrigger value="handled">
            Handled{data ? ` (${data.counts.handled})` : ""}
          </TabsTrigger>
          <TabsTrigger value="all">All</TabsTrigger>
        </TabsList>
      </Tabs>

      <div className="flex flex-wrap items-center gap-3">
        <div className="relative w-full sm:w-72">
          <Search
            aria-hidden
            className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
          />
          <Input
            type="search"
            aria-label="Search messages"
            placeholder="Search name, email or message"
            value={search}
            onChange={(e) => {
              setSearch(e.target.value);
              reset();
            }}
            className="pl-8"
          />
        </div>
        <div className="w-full sm:w-56">
          <OptionSelect
            value={topic}
            onValueChange={(v) => {
              setTopic(v as Topic | "");
              reset();
            }}
            options={topicOptions}
            placeholder="All topics"
          />
        </div>
        {selected.size > 0 ? (
          <div className="flex items-center gap-3 sm:ml-auto">
            <span className="text-ui text-muted-foreground">{selected.size} selected</span>
            <Button
              size="sm"
              disabled={markHandled.isPending}
              onClick={() => markHandled.mutate([...selected])}
            >
              <Check data-icon="inline-start" /> Mark handled
            </Button>
          </div>
        ) : null}
      </div>

      {messages.isPending ? (
        <Skeleton className="h-64" />
      ) : messages.isError ? (
        <Alert variant="destructive">
          <AlertDescription>{messages.error.message}</AlertDescription>
        </Alert>
      ) : items.length === 0 ? (
        <Empty className="border border-border bg-card">
          <EmptyHeader>
            <EmptyTitle>
              {q || topic
                ? "No messages match"
                : status === "open"
                  ? "No open messages"
                  : "No messages"}
            </EmptyTitle>
            <EmptyDescription>
              {q || topic
                ? "Try another search or topic."
                : "Messages from the contact form appear here, and every super admin gets an email."}
            </EmptyDescription>
          </EmptyHeader>
        </Empty>
      ) : (
        <>
          <div className="rounded-xl border border-border bg-card">
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead className="w-10">
                    <Checkbox
                      aria-label="Select every open message on this page"
                      checked={allSelected}
                      indeterminate={someSelected && !allSelected}
                      disabled={openItems.length === 0}
                      onCheckedChange={(on) => {
                        setSelected((prev) => {
                          const next = new Set(prev);
                          for (const m of openItems) {
                            if (on) next.add(m.id);
                            else next.delete(m.id);
                          }
                          return next;
                        });
                      }}
                    />
                  </TableHead>
                  <TableHead className="w-36">Received</TableHead>
                  <TableHead className="w-56">From</TableHead>
                  <TableHead className="w-44">Topic</TableHead>
                  <TableHead>Message</TableHead>
                  <TableHead className="w-24">Status</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {items.map((m) => (
                  <TableRow
                    key={m.id}
                    data-state={selected.has(m.id) ? "selected" : undefined}
                    className="cursor-pointer"
                    onClick={() => setOpenId(m.id)}
                  >
                    <TableCell onClick={(e) => e.stopPropagation()}>
                      <Checkbox
                        aria-label={`Select the message from ${m.name}`}
                        checked={selected.has(m.id)}
                        disabled={Boolean(m.handled_at)}
                        onCheckedChange={(on) => toggle(m.id, Boolean(on))}
                      />
                    </TableCell>
                    <TableCell className="whitespace-nowrap text-muted-foreground">
                      {formatDateTimeEat(m.created_at)}
                    </TableCell>
                    <TableCell>
                      <button
                        type="button"
                        className="max-w-56 truncate text-left font-medium outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring"
                        onClick={(e) => {
                          e.stopPropagation();
                          setOpenId(m.id);
                        }}
                      >
                        {m.name}
                      </button>
                      <p className="max-w-56 truncate text-caption text-muted-foreground">
                        {m.business ?? m.email}
                      </p>
                    </TableCell>
                    <TableCell>
                      <Badge variant="outline">{topicLabels[m.topic]}</Badge>
                    </TableCell>
                    <TableCell>
                      <p className="line-clamp-1 max-w-md text-muted-foreground">{m.message}</p>
                    </TableCell>
                    <TableCell className="text-muted-foreground">
                      {m.handled_at ? "Handled" : "Open"}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-ui text-muted-foreground" aria-live="polite">
              Showing {first}–{last} of {data?.total}
            </p>
            <div className="flex items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                disabled={page <= 1 || messages.isFetching}
                onClick={() => {
                  setPage((p) => p - 1);
                  setSelected(new Set());
                }}
              >
                <ChevronLeft data-icon="inline-start" /> Previous
              </Button>
              <span className="text-ui text-muted-foreground">
                Page {page} of {pages}
              </span>
              <Button
                variant="outline"
                size="sm"
                disabled={page >= pages || messages.isFetching}
                onClick={() => {
                  setPage((p) => p + 1);
                  setSelected(new Set());
                }}
              >
                Next <ChevronRight data-icon="inline-end" />
              </Button>
            </div>
          </div>
        </>
      )}

      <Sheet open={current !== null} onOpenChange={(open) => !open && setOpenId(null)}>
        <SheetContent className="data-[side=right]:sm:max-w-lg">
          {current ? (
            <MessageDetail
              message={current}
              pending={markHandled.isPending}
              onHandled={() => markHandled.mutate([current.id])}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </div>
  );
}

function MessageDetail({
  message: m,
  pending,
  onHandled,
}: {
  message: Message;
  pending: boolean;
  onHandled: () => void;
}) {
  const subject = encodeURIComponent(`Re: your message to Kivanta (${topicLabels[m.topic]})`);
  return (
    <>
      <SheetHeader>
        <SheetTitle>{m.name}</SheetTitle>
        <SheetDescription>
          {topicLabels[m.topic]}, received {formatDateTimeEat(m.created_at)}
        </SheetDescription>
      </SheetHeader>
      <div className="grid gap-5 overflow-y-auto px-4">
        <dl className="grid gap-3 text-ui">
          <div>
            <dt className="text-caption text-muted-foreground">Email</dt>
            <dd>
              <a className="underline underline-offset-4" href={`mailto:${m.email}`}>
                {m.email}
              </a>
            </dd>
          </div>
          {m.phone ? (
            <div>
              <dt className="text-caption text-muted-foreground">Phone or WhatsApp</dt>
              <dd>{m.phone}</dd>
            </div>
          ) : null}
          {m.business ? (
            <div>
              <dt className="text-caption text-muted-foreground">Business or app</dt>
              <dd>{m.business}</dd>
            </div>
          ) : null}
        </dl>
        <div>
          <p className="text-caption text-muted-foreground">Message</p>
          <p className="mt-1 text-body whitespace-pre-wrap">{m.message}</p>
        </div>
        {m.handled_at ? (
          <p className="text-caption text-muted-foreground">
            Handled {formatDateTimeEat(m.handled_at)}
          </p>
        ) : null}
      </div>
      <SheetFooter className="flex-row gap-2">
        <Button
          variant={m.handled_at ? "default" : "outline"}
          render={<a href={`mailto:${m.email}?subject=${subject}`} />}
          nativeButton={false}
        >
          <Mail data-icon="inline-start" /> Reply by email
        </Button>
        {m.handled_at ? null : (
          <Button disabled={pending} onClick={onHandled}>
            <Check data-icon="inline-start" /> Mark handled
          </Button>
        )}
      </SheetFooter>
    </>
  );
}
