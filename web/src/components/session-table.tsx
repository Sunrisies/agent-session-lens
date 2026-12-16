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

type SortKey =
  | "title"
  | "created_at"
  | "payload_bytes"
  | "store_bytes"
  | "workspace_bytes"
  | "messages";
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
  const base =
    "sticky top-[52px] z-20 h-9 bg-panel px-2.5 text-[11.5px] font-medium align-middle whitespace-nowrap";
  return (
    <th
      scope="col"
      aria-sort={active ? (sort.dir === "asc" ? "ascending" : "descending") : "none"}
      className={cn(
        base,
        "shadow-[inset_0_-1px_0_var(--hair)]",
        active ? "text-foreground" : "text-muted-foreground",
        className,
      )}
    >
      {sortKey ? (
        <button
          type="button"
          onClick={() => onSort(sortKey)}
          className={cn(
            "group flex w-full items-center gap-1 rounded-sm transition-colors outline-none",
            align === "right" && "flex-row-reverse",
            active ? "text-foreground" : "text-muted-foreground hover:text-foreground",
          )}
        >
          <span className="truncate">{label}</span>
          {active ? (
            sort.dir === "asc" ? (
              <ChevronUp className="size-3 shrink-0 text-signal" />
            ) : (
              <ChevronDown className="size-3 shrink-0 text-signal" />
            )
          ) : (
            <ChevronsUpDown className="size-3 shrink-0 opacity-0 transition-opacity group-hover:opacity-60" />
          )}
        </button>
      ) : (
        <span className="block truncate">{label}</span>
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
  const [activeDevice, setActiveDevice] = useState<string | null>(null);
  const [showAllSources, setShowAllSources] = useState(false);
  const [sort, setSort] = useState<{ key: SortKey; dir: SortDir }>({
    key: "payload_bytes",
    dir: "desc",
  });
  const [pageSize, setPageSize] = useState(100);
  const [page, setPage] = useState(1);

  const deviceCounts = useMemo(() => {
    const map = new Map<string, number>();
    for (const session of sessions) {
      map.set(session.device || "unknown", (map.get(session.device || "unknown") ?? 0) + 1);
    }
    return map;
  }, [sessions]);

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
      if (activeDevice && (session.device || "unknown") !== activeDevice) return false;
      if (!needle) return true;
      return (
        session.title.toLowerCase().includes(needle) ||
        (session.directory ?? "").toLowerCase().includes(needle) ||
        (session.device ?? "").toLowerCase().includes(needle)
      );
    });
  }, [sessions, query, active, activeDevice]);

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
  }, [query, activeKey, activeDevice, pageSize, sort.key, sort.dir]);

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
    <section aria-label="会话列表" className="rounded-lg bg-panel shadow-elev1">
      <div className="flex flex-wrap items-center gap-x-2 gap-y-2 px-3 py-2.5">
        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-subtle" />
          <Input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="搜索标题 / 工作区路径 / 设备"
            aria-label="搜索会话"
            spellCheck={false}
            className="w-[268px] pr-7 pl-8 text-[12.5px]"
          />
          {query ? (
            <button
              type="button"
              onClick={() => setQuery("")}
              aria-label="清除搜索"
              className="absolute top-1/2 right-2 -translate-y-1/2 rounded-full p-0.5 text-subtle hover:text-foreground"
            >
              <X className="size-3" />
            </button>
          ) : null}
        </div>

        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => { setActive([]); setActiveDevice(null); }}
            aria-pressed={active.length === 0 && activeDevice === null}
            className={cn(
              "inline-flex h-7 shrink-0 items-center gap-1.5 rounded-md px-2 text-[11.5px] transition-colors",
              active.length === 0 && activeDevice === null
                ? "bg-panel-3 font-medium text-foreground"
                : "text-muted-foreground hover:bg-panel-2 hover:text-foreground",
            )}
          >
            全部
            <span className="tnum text-subtle">{formatInt(sessions.length)}</span>
          </button>

          {(showAllSources ? SOURCES : SOURCES.slice(0, 4)).map((meta) => {
            const on = active.includes(meta.id);
            const count = counts.get(meta.id) ?? 0;
            return (
              <button
                key={meta.id}
                type="button"
                onClick={() => toggleSource(meta.id)}
                aria-pressed={on}
                className={cn(
                  "inline-flex h-7 shrink-0 items-center gap-1.5 rounded-md px-2 text-[11.5px] transition-colors",
                  on ? "font-medium text-foreground" : "text-muted-foreground hover:bg-panel-2 hover:text-foreground",
                  count === 0 && !on && "opacity-45",
                )}
                style={on ? {
                  backgroundColor: sourceSoftColor(meta.id),
                  boxShadow: `inset 0 0 0 1px color-mix(in oklab, ${sourceColor(meta.id)} 34%, transparent)`,
                } : undefined}
              >
                <span className="size-2 rounded-full" style={{ backgroundColor: sourceColor(meta.id) }} />
                {meta.label}
                <span className="tnum text-subtle">{count}</span>
              </button>
            );
          })}

          {SOURCES.length > 4 ? (
            <button
              type="button"
              onClick={() => setShowAllSources((v) => !v)}
              className="inline-flex h-7 shrink-0 items-center rounded-md px-2 text-[11px] text-subtle transition-colors hover:bg-panel-2 hover:text-foreground"
              aria-label={showAllSources ? "收起来源筛选" : "展开全部来源"}
            >
              {showAllSources ? "收起" : `+${SOURCES.length - 4}`}
            </button>
          ) : null}

          {deviceCounts.size > 1 ? (
            <>
              <span className="mx-0.5 h-4 w-px shrink-0 bg-hair" />
              {Array.from(deviceCounts.entries())
                .sort((a, b) => b[1] - a[1])
                .map(([name, count]) => (
                  <button
                    key={name}
                    type="button"
                    onClick={() => setActiveDevice((prev) => (prev === name ? null : name))}
                    aria-pressed={activeDevice === name}
                    className={cn(
                      "inline-flex h-7 shrink-0 items-center gap-1.5 rounded-md px-2 font-mono text-[11px] transition-colors",
                      activeDevice === name
                        ? "bg-signal/15 font-medium text-signal"
                        : "text-muted-foreground hover:bg-panel-2 hover:text-foreground",
                    )}
                    title={`只看设备 ${name}`}
                  >
                    {name}
                    <span className="tnum text-subtle">{count}</span>
                  </button>
                ))}
            </>
          ) : null}

        </div>
        <div className="ml-auto flex items-center gap-2.5 text-[11px] text-subtle">
          {scanning ? (
            <span className="flex items-center gap-1.5 font-medium text-signal">
              <span className="size-1.5 rounded-full bg-signal pulse-dot" />
              扫描中
            </span>
          ) : null}
          <span className="tnum">
            排序 {SORT_LABELS[sort.key]} {sort.dir === "desc" ? "↓" : "↑"}
          </span>
        </div>
      </div>

      <div className="max-sm:overflow-x-auto">
        <table className="w-full min-w-[560px] table-fixed border-separate border-spacing-0 text-[12.5px]">
          <thead>
            <tr>
              <Th label="来源" sort={sort} onSort={toggleSort} className="w-[116px]" />
              {deviceCounts.size > 1 ? (
                <Th label="设备" sort={sort} onSort={toggleSort} className="w-[112px]" />
              ) : null}
              <Th label="标题" sortKey="title" sort={sort} onSort={toggleSort} />
              <Th
                label="工作区路径"
                sort={sort}
                onSort={toggleSort}
                className="hidden w-[184px] lg:table-cell 2xl:w-[300px]"
              />
              <Th
                label="创建时间"
                sortKey="created_at"
                sort={sort}
                onSort={toggleSort}
                className="w-[132px]"
              />
              <Th
                label="对话正文"
                sortKey="payload_bytes"
                sort={sort}
                onSort={toggleSort}
                align="right"
                className="w-[172px]"
              />
              <Th
                label="消息 · parts"
                sortKey="messages"
                sort={sort}
                onSort={toggleSort}
                align="right"
                className="w-[128px]"
              />
              <Th
                label="模型"
                sort={sort}
                onSort={toggleSort}
                className="hidden w-[168px] 2xl:table-cell"
              />
            </tr>
          </thead>

          <tbody className="[&>tr:last-child>td]:shadow-none">
            {rows.length === 0 ? (
              <tr>
                <td colSpan={7} className="px-4 py-16 text-center">
                  <div className="mx-auto flex max-w-[340px] flex-col items-center gap-2">
                    <span className="text-[11px] font-medium tracking-[0.16em] text-subtle">
                      NO MATCH
                    </span>
                    <p className="text-[13px] text-muted-foreground">
                      {sessions.length === 0 ? "还没有任何会话记录" : "没有匹配的会话"}
                    </p>
                    <p className="text-[11.5px] text-subtle">
                      {sessions.length === 0
                        ? "等待后端扫描完成，或点击右上角重新扫描"
                        : `${formatInt(sessions.length)} 个会话被当前筛选条件排除了`}
                    </p>
                    {sessions.length > 0 ? (
                      <Button
                        variant="outline"
                        size="sm"
                        className="mt-1"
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
                      "group cursor-pointer transition-colors outline-none",
                      "hover:bg-panel-2 focus-visible:bg-panel-2",
                      selected &&
                        "bg-signal/[0.07] shadow-[inset_2px_0_0_var(--signal)] hover:bg-signal/[0.09]",
                    )}
                  >
                    <td className="h-[38px] px-2.5 shadow-[inset_0_-1px_0_var(--hair)]">
                      <SourceBadge id={session.source} />
                    </td>

                    {deviceCounts.size > 1 ? (
                      <td className="h-[38px] px-2.5 shadow-[inset_0_-1px_0_var(--hair)]">
                        <span
                          className="block truncate font-mono text-[11px] text-muted-foreground"
                          title={session.device || "unknown"}
                        >
                          {session.device || "unknown"}
                        </span>
                      </td>
                    ) : null}

                    <td className="h-[38px] px-2.5 shadow-[inset_0_-1px_0_var(--hair)]">
                      <div className="flex items-center gap-1.5 overflow-hidden">
                        <span
                          className={cn(
                            "truncate text-[12.5px] leading-5",
                            !session.title && "text-subtle italic",
                          )}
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

                    <td className="hidden h-[38px] px-2.5 shadow-[inset_0_-1px_0_var(--hair)] lg:table-cell">
                      <span
                        className="block truncate text-[11px] text-muted-foreground"
                        title={session.directory ?? "未记录工作区路径"}
                      >
                        {session.directory ?? "—"}
                      </span>
                    </td>

                    <td className="h-[38px] px-2.5 shadow-[inset_0_-1px_0_var(--hair)]">
                      <span
                        className="block text-[11.5px] tabular-nums text-muted-foreground"
                        title={formatTimestamp(session.created_at)}
                      >
                        {formatDateTime(session.created_at)}
                      </span>
                    </td>

                    <td className="h-[38px] px-2.5 shadow-[inset_0_-1px_0_var(--hair)]">
                      <div className="flex items-center justify-end gap-2">
                        <span className="h-1.5 w-[52px] shrink-0 overflow-hidden rounded-full bg-sunken">
                          <span
                            className="block h-full rounded-full"
                            style={{
                              width: `${percentOf(session.payload_bytes, maxPayload)}%`,
                              backgroundColor: sourceColor(session.source),
                            }}
                          />
                        </span>
                        <span
                          className="w-[70px] shrink-0 text-right text-[12.5px] font-medium tabular-nums text-foreground"
                          title={`${formatInt(session.payload_bytes)} B`}
                        >
                          {formatBytes(session.payload_bytes)}
                        </span>
                      </div>
                    </td>

                    <td className="h-[38px] px-2.5 text-right shadow-[inset_0_-1px_0_var(--hair)]">
                      <span className="text-[12.5px] tabular-nums whitespace-nowrap text-foreground">
                        {formatInt(session.messages)}
                        <span className="text-subtle"> · </span>
                        <span className="text-[11.5px] text-muted-foreground">
                          {formatInt(session.parts)}
                        </span>
                      </span>
                    </td>

                    <td className="hidden h-[38px] px-2.5 shadow-[inset_0_-1px_0_var(--hair)] 2xl:table-cell">
                      <span
                        className="block truncate text-[11px] text-muted-foreground"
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

      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 px-3 py-2.5 shadow-[inset_0_1px_0_var(--hair)]">
        <span className="text-[11px] tabular-nums text-muted-foreground">
          {sorted.length === 0
            ? "0 行"
            : `${formatInt(start + 1)}–${formatInt(Math.min(start + pageSize, sorted.length))} / ${formatInt(sorted.length)} 行`}
        </span>
        <span className="hidden text-[11px] tabular-nums text-subtle sm:inline">
          正文合计 {formatBytes(filteredPayload)}
        </span>

        <div className="ml-auto flex items-center gap-2">
          <span className="text-[11px] text-subtle">每页</span>
          <Select value={String(pageSize)} onValueChange={(value) => setPageSize(Number(value))}>
            <SelectTrigger size="sm" className="w-[68px]" aria-label="每页行数">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {PAGE_SIZES.map((size) => (
                <SelectItem key={size} value={String(size)}>
                  {size}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <div className="flex items-center gap-1">
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="上一页"
              disabled={currentPage <= 1}
              onClick={() => setPage((value) => Math.max(1, value - 1))}
            >
              <ChevronLeft />
            </Button>
            <span className="min-w-[62px] text-center text-[12px] tabular-nums text-foreground">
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
