import { useEffect, useMemo, useState } from "react";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  ChevronsUpDown,
  Search,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Marker, SourceBadge } from "@/components/source-badge";
import { SOURCES, sourceColor, sourceSoftColor } from "@/lib/sources";
import { formatBytes, formatDateTime, formatInt, formatTimestamp, percentOf } from "@/lib/format";
import { cn } from "@/lib/utils";
import type { SessionRecord } from "@/types";

type SortKey = "title" | "created_at" | "payload_bytes" | "store_bytes" | "workspace_bytes" | "messages";
type SortDir = "asc" | "desc";

const SORT_LABELS: Record<SortKey, string> = {
  title: "标题",
  created_at: "创建时间",
  payload_bytes: "对话正文",
  store_bytes: "实际落盘",
  workspace_bytes: "工作区",
  messages: "消息数",
};

const PAGE_SIZES = [50, 100, 200];

function compare(a: SessionRecord, b: SessionRecord, key: SortKey): number {
  switch (key) {
    case "title":
      return a.title.localeCompare(b.title, "zh-Hans-CN");
    case "created_at":
      return a.created_at - b.created_at;
    case "payload_bytes":
      return a.payload_bytes - b.payload_bytes;
    case "store_bytes":
      return a.store_bytes - b.store_bytes;
    case "workspace_bytes":
      return a.workspace_bytes - b.workspace_bytes;
    case "messages":
      return a.messages - b.messages || a.parts - b.parts;
  }
}

function Th({
  label,
  sortKey,
  sort,
  onSort,
  align = "left",
  className,
}: {
  label: string;
  sortKey?: SortKey;
  sort: { key: SortKey; dir: SortDir };
  onSort: (key: SortKey) => void;
  align?: "left" | "right";
  className?: string;
}) {
  const active = sortKey !== undefined && sort.key === sortKey;
  return (
    <th
      scope="col"
      aria-sort={active ? (sort.dir === "asc" ? "ascending" : "descending") : "none"}
      className={cn(
        "sticky top-[52px] z-20 h-8 border-b border-border bg-panel px-2 align-middle",
        className,
      )}
    >
      {sortKey ? (
        <button
          type="button"
          onClick={() => onSort(sortKey)}
          className={cn(
            "group flex w-full items-center gap-1 font-mono text-[9.5px] tracking-[0.1em] transition-colors outline-none",
            align === "right" && "flex-row-reverse",
            active ? "text-foreground" : "text-subtle hover:text-muted-foreground",
          )}
        >
          <span className="truncate">{label}</span>
          {active ? (
            sort.dir === "asc" ? (
              <ChevronUp className="size-2.5 shrink-0 text-signal" />
            ) : (
              <ChevronDown className="size-2.5 shrink-0 text-signal" />
            )
          ) : (
            <ChevronsUpDown className="size-2.5 shrink-0 opacity-0 transition-opacity group-hover:opacity-50" />
          )}
        </button>
      ) : (
        <span className="block truncate font-mono text-[9.5px] tracking-[0.1em] text-subtle">
          {label}
        </span>
      )}
    </th>
  );
}

export function SessionTable({
  sessions,
  scanning,
  selectedKey,
  onSelect,
}: {
  sessions: SessionRecord[];
  scanning: boolean;
  selectedKey: string | null;
  onSelect: (session: SessionRecord) => void;
}) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState<string[]>([]);
  const [sort, setSort] = useState<{ key: SortKey; dir: SortDir }>({
    key: "payload_bytes",
    dir: "desc",
  });
  const [pageSize, setPageSize] = useState(100);
  const [page, setPage] = useState(1);

  const counts = useMemo(() => {
    const map = new Map<string, number>();
    for (const session of sessions) {
      map.set(session.source, (map.get(session.source) ?? 0) + 1);
    }
    return map;
  }, [sessions]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const selected = new Set(active);
    return sessions.filter((session) => {
      if (selected.size > 0 && !selected.has(session.source)) return false;
      if (!needle) return true;
      return (
        session.title.toLowerCase().includes(needle) ||
        (session.directory ?? "").toLowerCase().includes(needle)
      );
    });
  }, [sessions, query, active]);

  const sorted = useMemo(() => {
    const direction = sort.dir === "asc" ? 1 : -1;
    return [...filtered].sort(
      (a, b) => (compare(a, b, sort.key) || a.payload_bytes - b.payload_bytes) * direction,
    );
  }, [filtered, sort]);

  const maxPayload = useMemo(
    () => filtered.reduce((max, session) => Math.max(max, session.payload_bytes), 0),
    [filtered],
  );

  const filteredPayload = useMemo(
    () => filtered.reduce((sum, session) => sum + session.payload_bytes, 0),
    [filtered],
  );

  const pageCount = Math.max(1, Math.ceil(sorted.length / pageSize));
  const currentPage = Math.min(page, pageCount);
  const start = (currentPage - 1) * pageSize;
  const rows = sorted.slice(start, start + pageSize);
  const activeKey = active.join(",");

  useEffect(() => {
    setPage(1);
  }, [query, activeKey, pageSize, sort.key, sort.dir]);

  const toggleSource = (id: string) => {
    setActive((current) =>
      current.includes(id) ? current.filter((item) => item !== id) : [...current, id],
    );
  };

  const toggleSort = (key: SortKey) => {
    setSort((current) =>
      current.key === key
        ? { key, dir: current.dir === "desc" ? "asc" : "desc" }
        : { key, dir: "desc" },
    );
  };

  return (
    <section aria-label="会话列表" className="border border-border bg-panel">
      <div className="flex flex-wrap items-center gap-2 border-b border-border px-3 py-2">
        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 left-2 size-3 -translate-y-1/2 text-subtle" />
          <Input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="搜索标题或工作区路径"
            aria-label="搜索会话"
            spellCheck={false}
            className="w-[260px] pr-6 pl-7 font-mono text-[11px]"
          />
          {query ? (
            <button
              type="button"
              onClick={() => setQuery("")}
              aria-label="清除搜索"
              className="absolute top-1/2 right-1.5 -translate-y-1/2 rounded-sm p-0.5 text-subtle hover:text-foreground"
            >
              <X className="size-2.5" />
            </button>
          ) : null}
        </div>

        <div className="flex flex-wrap items-center gap-1">
          <button
            type="button"
            onClick={() => setActive([])}
            aria-pressed={active.length === 0}
            className={cn(
              "inline-flex h-6 items-center gap-1.5 rounded-sm border px-1.5 font-mono text-[10.5px] transition-colors",
              active.length === 0
                ? "border-border-strong bg-panel-2 text-foreground"
                : "border-transparent text-muted-foreground hover:bg-panel-2 hover:text-foreground",
            )}
          >
            全部
            <span className="tabular-nums text-subtle">{formatInt(sessions.length)}</span>
          </button>

          {SOURCES.map((meta) => {
            const on = active.includes(meta.id);
            const count = counts.get(meta.id) ?? 0;
            return (
              <button
                key={meta.id}
                type="button"
                onClick={() => toggleSource(meta.id)}
                aria-pressed={on}
                className={cn(
                  "inline-flex h-6 items-center gap-1.5 rounded-sm border px-1.5 font-mono text-[10.5px] transition-colors",
                  on
                    ? "text-foreground"
                    : "border-transparent text-muted-foreground hover:bg-panel-2 hover:text-foreground",
                  count === 0 && !on && "opacity-45",
                )}
                style={
                  on
                    ? {
                        backgroundColor: sourceSoftColor(meta.id),
                        borderColor: `color-mix(in oklab, ${sourceColor(meta.id)} 30%, transparent)`,
                      }
                    : undefined
                }
              >
                <span
                  className="size-1.5 rounded-full"
                  style={{ backgroundColor: sourceColor(meta.id) }}
                />
                {meta.label}
                <span className="tabular-nums text-subtle">{count}</span>
              </button>
            );
          })}
        </div>

        <div className="ml-auto flex items-center gap-2 font-mono text-[9.5px] text-subtle">
          {scanning ? (
            <span className="flex items-center gap-1 text-signal">
              <span className="size-1.5 rounded-full bg-signal pulse-dot" />
              扫描中
            </span>
          ) : null}
          <span>
            排序 {SORT_LABELS[sort.key]} {sort.dir === "desc" ? "↓" : "↑"}
          </span>
        </div>
      </div>

      <div className="max-sm:overflow-x-auto">
      <table className="w-full min-w-[520px] table-fixed border-separate border-spacing-0 text-[12px]">
        <thead>
          <tr>
            <Th label="来源" sort={sort} onSort={toggleSort} className="w-[100px]" />
            <Th label="标题" sortKey="title" sort={sort} onSort={toggleSort} />
            <Th
              label="工作区路径"
              sort={sort}
              onSort={toggleSort}
              className="hidden w-[180px] lg:table-cell 2xl:w-[300px]"
            />
            <Th
              label="创建时间"
              sortKey="created_at"
              sort={sort}
              onSort={toggleSort}
              className="w-[128px]"
            />
            <Th
              label="对话正文"
              sortKey="payload_bytes"
              sort={sort}
              onSort={toggleSort}
              align="right"
              className="w-[168px]"
            />
            <Th
              label="消息 · parts"
              sortKey="messages"
              sort={sort}
              onSort={toggleSort}
              align="right"
              className="w-[124px]"
            />
            <Th
              label="模型"
              sort={sort}
              onSort={toggleSort}
              className="hidden w-[168px] 2xl:table-cell"
            />
          </tr>
        </thead>

        <tbody>
          {rows.length === 0 ? (
            <tr>
              <td colSpan={7} className="px-4 py-14 text-center">
                <div className="mx-auto flex max-w-[320px] flex-col items-center gap-2">
                  <span className="font-mono text-[9.5px] tracking-[0.16em] text-subtle">
                    NO MATCH
                  </span>
                  <p className="text-[12.5px] text-muted-foreground">
                    {sessions.length === 0 ? "还没有任何会话记录" : "没有匹配的会话"}
                  </p>
                  <p className="font-mono text-[10.5px] text-subtle">
                    {sessions.length === 0
                      ? "等待后端扫描完成，或点击右上角重新扫描"
                      : `${formatInt(sessions.length)} 个会话被当前筛选条件排除了`}
                  </p>
                  {sessions.length > 0 ? (
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => {
                        setQuery("");
                        setActive([]);
                      }}
                    >
                      清除筛选
                    </Button>
                  ) : null}
                </div>
              </td>
            </tr>
          ) : (
            rows.map((session) => {
              const selected = selectedKey === `${session.source}:${session.id}`;
              return (
                <tr
                  key={`${session.source}:${session.id}`}
                  tabIndex={0}
                  aria-selected={selected}
                  onClick={() => onSelect(session)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      onSelect(session);
                    }
                  }}
                  className={cn(
                    "cursor-pointer transition-colors outline-none",
                    "hover:bg-panel-2/60 focus-visible:bg-panel-2/70",
                    selected && "bg-signal/[0.06] shadow-[inset_2px_0_0_var(--signal)]",
                  )}
                >
                  <td className="border-b border-border/60 px-2 py-1">
                    <SourceBadge id={session.source} />
                  </td>

                  <td className="border-b border-border/60 px-2 py-1">
                    <div className="flex items-center gap-1.5 overflow-hidden">
                      <span
                        className={cn("truncate leading-5", !session.title && "text-subtle italic")}
                        title={session.title || "未命名会话"}
                      >
                        {session.title || "未命名会话"}
                      </span>
                      {session.parent_id ? (
                        <Marker title={`父会话：${session.parent_id}`}>子会话</Marker>
                      ) : null}
                      {session.archived ? <Marker>已归档</Marker> : null}
                    </div>
                  </td>

                  <td className="hidden border-b border-border/60 px-2 py-1 lg:table-cell">
                    <span
                      className="block truncate font-mono text-[10.5px] text-muted-foreground"
                      title={session.directory ?? "未记录工作区路径"}
                    >
                      {session.directory ?? "—"}
                    </span>
                  </td>

                  <td className="border-b border-border/60 px-2 py-1">
                    <span
                      className="block font-mono text-[11px] tabular-nums text-muted-foreground"
                      title={formatTimestamp(session.created_at)}
                    >
                      {formatDateTime(session.created_at)}
                    </span>
                  </td>

                  <td className="border-b border-border/60 px-2 py-1">
                    <div className="flex flex-col items-end gap-1">
                      <span
                        className="font-mono text-[11.5px] tabular-nums"
                        title={`${formatInt(session.payload_bytes)} B`}
                      >
                        {formatBytes(session.payload_bytes)}
                      </span>
                      <span className="block h-[3px] w-full bg-panel-2">
                        <span
                          className="block h-full"
                          style={{
                            width: `${percentOf(session.payload_bytes, maxPayload)}%`,
                            backgroundColor: sourceColor(session.source),
                          }}
                        />
                      </span>
                    </div>
                  </td>

                  <td className="border-b border-border/60 px-2 py-1 text-right">
                    <span className="font-mono text-[11px] tabular-nums whitespace-nowrap text-muted-foreground">
                      {formatInt(session.messages)}
                      <span className="text-subtle"> · </span>
                      <span className="text-subtle">{formatInt(session.parts)}</span>
                    </span>
                  </td>

                  <td className="hidden border-b border-border/60 px-2 py-1 xl:table-cell">
                    <span
                      className="block truncate font-mono text-[10.5px] text-muted-foreground"
                      title={session.models.length ? session.models.join(", ") : "未记录模型"}
                    >
                      {session.models.length ? session.models.join(" · ") : "—"}
                    </span>
                  </td>
                </tr>
              );
            })
          )}
        </tbody>
      </table>
      </div>

      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 border-t border-border px-3 py-2">
        <span className="font-mono text-[10px] tabular-nums text-subtle">
          {sorted.length === 0
            ? "0 行"
            : `${formatInt(start + 1)}–${formatInt(Math.min(start + pageSize, sorted.length))} / ${formatInt(sorted.length)} 行`}
        </span>
        <span className="hidden font-mono text-[10px] tabular-nums text-subtle sm:inline">
          · 正文合计 {formatBytes(filteredPayload)}
        </span>

        <div className="ml-auto flex items-center gap-2">
          <span className="font-mono text-[9.5px] text-subtle">每页</span>
          <Select value={String(pageSize)} onValueChange={(value) => setPageSize(Number(value))}>
            <SelectTrigger size="sm" className="w-[62px] font-mono" aria-label="每页行数">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {PAGE_SIZES.map((size) => (
                <SelectItem key={size} value={String(size)} className="font-mono">
                  {size}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <div className="flex items-center gap-0.5">
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="上一页"
              disabled={currentPage <= 1}
              onClick={() => setPage((value) => Math.max(1, value - 1))}
            >
              <ChevronLeft />
            </Button>
            <span className="min-w-[58px] text-center font-mono text-[10.5px] tabular-nums text-muted-foreground">
              {currentPage} / {pageCount}
            </span>
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="下一页"
              disabled={currentPage >= pageCount}
              onClick={() => setPage((value) => Math.min(pageCount, value + 1))}
            >
              <ChevronRight />
            </Button>
          </div>
        </div>
      </div>
    </section>
  );
}
