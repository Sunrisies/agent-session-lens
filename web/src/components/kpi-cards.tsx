import { useMemo } from "react";
import type * as React from "react";
import { CircleHelp } from "lucide-react";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { SourceBar, type Segment } from "@/components/source-bar";
import { SOURCE_IDS, sourceColor, sourceLabel } from "@/lib/sources";
import { formatBytes, formatBytesParts, formatInt, formatTokens, formatTokensParts } from "@/lib/format";
import { cn } from "@/lib/utils";
import type { LensState } from "@/types";

type Bucket = { sessions: number; payload: number; store: number; workspace: number };

/** 五张卡共用外壳：背景 + 一层浅阴影，数字与分组条贴底对齐 */
function Card({
  label,
  hint,
  aside,
  children,
  className,
}: {
  label: string;
  hint?: string;
  aside?: string;
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <article
      className={cn(
        "flex min-w-0 flex-col rounded-lg bg-panel px-4 pt-3.5 pb-3 shadow-elev1",
        className,
      )}
    >
      <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5">
        <span className="shrink-0 text-[11.5px] font-medium tracking-[0.06em] whitespace-nowrap text-muted-foreground">
          {label}
        </span>
        {hint ? (
          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                className="shrink-0 rounded-full text-subtle transition-colors hover:text-foreground"
                aria-label={`${label}的统计口径`}
              >
                <CircleHelp className="size-3.5" />
              </button>
            </TooltipTrigger>
            <TooltipContent>{hint}</TooltipContent>
          </Tooltip>
        ) : null}
        {aside ? (
          <span className="ml-auto text-[11px] whitespace-nowrap text-subtle" title={aside}>
            {aside}
          </span>
        ) : null}
      </div>

      {children}
    </article>
  );
}

function BigNumber({
  value,
  unit,
  exact,
  tone,
}: {
  value: string;
  unit: string;
  exact: string;
  tone?: "signal";
}) {
  return (
    <div className="mt-2 flex items-baseline gap-1.5" title={exact}>
      <span
        className={cn(
          "text-[26px] leading-none font-semibold tracking-tight tnum",
          tone === "signal" ? "text-signal" : "text-foreground",
        )}
      >
        {value}
      </span>
      {unit ? (
        <span className="text-[12.5px] font-medium text-muted-foreground">{unit}</span>
      ) : null}
    </div>
  );
}

export function KpiCards({ state }: { state: LensState }) {
  const { bySource, measuredDirs, sharedSessions, archived } = useMemo(() => {
    const map = new Map<string, Bucket>();
    let measured = 0;
    let shared = 0;
    let archivedCount = 0;

    for (const session of state.sessions) {
      const bucket = map.get(session.source) ?? { sessions: 0, payload: 0, store: 0, workspace: 0 };
      bucket.sessions += 1;
      bucket.payload += session.payload_bytes;
      bucket.store += session.store_bytes;
      if (session.workspace_state === "measured") bucket.workspace += session.workspace_bytes;
      map.set(session.source, bucket);

      if (session.workspace_state === "measured") measured += 1;
      if (session.workspace_state === "shared") shared += 1;
      if (session.archived) archivedCount += 1;
    }

    return { bySource: map, measuredDirs: measured, sharedSessions: shared, archived: archivedCount };
  }, [state.sessions]);

  const segments = (field: keyof Bucket): Segment[] =>
    SOURCE_IDS.filter((id) => bySource.has(id)).map((id) => ({
      id,
      value: bySource.get(id)?.[field] ?? 0,
    }));

  const totals = state.totals;
  const payload = formatBytesParts(totals.payload_bytes);
  const store = formatBytesParts(totals.store_bytes);
  const workspace = formatBytesParts(totals.workspace_bytes);
  const tokens = formatTokensParts(totals.tokens);
  const activeSources = SOURCE_IDS.filter((id) => (bySource.get(id)?.sessions ?? 0) > 0).length;
  const ratio = totals.payload_bytes > 0 ? totals.store_bytes / totals.payload_bytes : 0;
  const avgPayload = totals.sessions > 0 ? totals.payload_bytes / totals.sessions : 0;

  /** 只有部分来源记录了 token，堆叠条按来源分色，图例列出记录到的来源 */
  const tokenSegments: Segment[] = state.sources
    .filter((source) => source.id)
    .map((source) => ({ id: source.id, value: source.tokens ?? 0 }));
  const tokenSources = tokenSegments.filter((segment) => segment.value > 0);

  return (
    <section
      aria-label="总览指标"
      className="grid auto-rows-fr grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-6 2xl:grid-cols-5"
    >

      <Card
        label="会话总数"
        hint="本机 6 种 agent 的会话合计。已归档与子会话都计入。"
        aside={`${activeSources}/${state.sources.length} 来源 · ${formatInt(archived)} 已归档`}
      >
        <BigNumber value={formatInt(totals.sessions)} unit="个" exact={`${formatInt(totals.sessions)} 个会话`} />
        <div className="mt-auto">
          <SourceBar segments={segments("sessions")} unit="count" className="mt-3" />
        </div>
      </Card>

      <Card
        label="对话正文"
        hint="会话正文的精确字节：所有 message.data + part.data 的 UTF-8 长度，不含数据库开销。"
        aside={`平均 ${formatBytes(avgPayload)}/会话`}
      >
        <BigNumber
          value={payload.value}
          unit={payload.unit}
          exact={`${formatInt(totals.payload_bytes)} 字节`}
        />
        <div className="mt-auto">
          <SourceBar segments={segments("payload")} className="mt-3" />
        </div>
      </Card>

      <Card
        label="实际落盘"
        hint="会话在源存储里真实占用的磁盘空间。JSONL 源为文件大小；SQLite 源按「整库体积 × 该会话正文占比」分摊，属估算。"
        aside={`整库/正文 ${ratio.toFixed(1)}×`}
      >
        <BigNumber
          value={store.value}
          unit={store.unit}
          exact={`${formatInt(totals.store_bytes)} 字节（SQLite 源为估算）`}
        />
        <div className="mt-auto">
          <SourceBar segments={segments("store")} className="mt-3" />
        </div>
      </Card>

      <Card
        label="工作区占用"
        hint="会话工作区目录的递归大小。同一绝对路径只由一个会话计入，其余标记为共享，因此合计不与明细矛盾。"
        aside={`${formatInt(measuredDirs)} 目录 · ${formatInt(sharedSessions)} 共享`}
      >
        <BigNumber
          value={workspace.value}
          unit={workspace.unit}
          exact={`${formatInt(totals.workspace_bytes)} 字节`}
        />
        <div className="mt-auto">
          <SourceBar segments={segments("workspace")} className="mt-3" />
        </div>
      </Card>

      <Card
        label="Token 总量"
        hint="SQLite 源取会话内每条 message 的 input + output + reasoning 之和；Pi、Cline 取每条回复/回合记录的用量；Codex 取 rollout 结束时的线程累计值，同一线程的多个文件只计一次。Gemini、Qoder、Claude 不记录 token，总量不含它们。"
        aside={`精确 ${formatInt(totals.tokens)}`}
        className="sm:col-span-2 xl:col-span-2 2xl:col-span-1"
      >
        <BigNumber
          value={tokens.value}
          unit={tokens.unit}
          exact={`${formatInt(totals.tokens)} tokens`}
          tone="signal"
        />
        <div className="mt-auto">
          <SourceBar segments={tokenSegments} unit="tokens" footer={false} className="mt-3" />
          <div className="mt-2 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[11px]">
            {tokenSources.length > 0 ? (
              tokenSources.map((segment) => (
                <span key={segment.id} className="inline-flex items-center gap-1">
                  <span
                    className="size-2 shrink-0 rounded-full"
                    style={{ backgroundColor: sourceColor(segment.id) }}
                  />
                  <span className="text-muted-foreground">{sourceLabel(segment.id)}</span>
                  <span className="tnum font-medium text-foreground">
                    {formatTokens(segment.value)}
                  </span>
                </span>
              ))
            ) : (
              <span className="text-subtle">本机还没有来源记录 token</span>
            )}
          </div>
          <p className="mt-1.5 text-[11px] leading-snug text-subtle">
            仅 {tokenSources.map((s) => sourceLabel(s.id)).join(" / ") || "—"} 记录 token
          </p>
        </div>
      </Card>
    </section>
  );
}

export function KpiCardsSkeleton() {
  return (
    <div className="grid auto-rows-fr grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-6 2xl:grid-cols-5">
      {[0, 1, 2, 3, 4].map((index) => (
        <div key={index} className="flex flex-col rounded-lg bg-panel px-4 pt-3.5 pb-3 shadow-elev1">
          <div className="flex items-center">
            <span className="h-3 w-20 animate-pulse rounded-sm bg-panel-2" />
            <span className="ml-auto h-3 w-16 animate-pulse rounded-sm bg-panel-2" />
          </div>
          <div className="mt-2.5 h-7 w-24 animate-pulse rounded-sm bg-panel-2" />
          <div className="mt-auto">
            <div className="mt-3 h-2 w-full animate-pulse rounded-full bg-panel-2" />
            <div className="mt-2 h-3 w-28 animate-pulse rounded-sm bg-panel-2" />
          </div>
        </div>
      ))}
    </div>
  );
}
