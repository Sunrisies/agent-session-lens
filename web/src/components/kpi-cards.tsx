import { useMemo } from "react";
import { CircleHelp } from "lucide-react";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { SourceBar, type Segment, type SegmentUnit } from "@/components/source-bar";
import { SOURCE_IDS } from "@/lib/sources";
import { formatBytes, formatBytesParts, formatInt } from "@/lib/format";
import type { LensState } from "@/types";

type Bucket = { sessions: number; payload: number; store: number; workspace: number };

function KpiCard({
  label,
  value,
  unit,
  segments,
  segmentUnit,
  aside,
  hint,
  exact,
}: {
  label: string;
  value: string;
  unit: string;
  segments: Segment[];
  segmentUnit?: SegmentUnit;
  aside: string;
  hint?: string;
  exact?: string;
}) {
  return (
    <div className="min-w-0 bg-panel px-3.5 pt-2.5 pb-2">
      <div className="flex items-center gap-1.5">
        <span className="font-mono text-[9.5px] tracking-[0.14em] text-subtle">{label}</span>
        {hint ? (
          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                className="rounded-full text-subtle transition-colors hover:text-foreground"
                aria-label={`${label}的统计口径`}
              >
                <CircleHelp className="size-3" />
              </button>
            </TooltipTrigger>
            <TooltipContent>{hint}</TooltipContent>
          </Tooltip>
        ) : null}
        <span className="ml-auto truncate font-mono text-[9.5px] text-subtle" title={aside}>
          {aside}
        </span>
      </div>

      <div className="mt-1.5 flex items-baseline gap-1.5" title={exact}>
        <span className="font-mono text-[23px] leading-none tracking-tight tabular-nums">
          {value}
        </span>
        <span className="font-mono text-[10.5px] text-muted-foreground">{unit}</span>
      </div>

      <SourceBar segments={segments} unit={segmentUnit} className="mt-2.5" />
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
  const activeSources = SOURCE_IDS.filter((id) => (bySource.get(id)?.sessions ?? 0) > 0).length;
  const ratio = totals.payload_bytes > 0 ? totals.store_bytes / totals.payload_bytes : 0;
  const avgPayload = totals.sessions > 0 ? totals.payload_bytes / totals.sessions : 0;

  return (
    <section
      aria-label="总览指标"
      className="grid grid-cols-1 gap-px border border-border bg-border sm:grid-cols-2 xl:grid-cols-4"
    >
      <KpiCard
        label="会话总数"
        value={formatInt(totals.sessions)}
        unit="个"
        segments={segments("sessions")}
        segmentUnit="count"
        aside={`${activeSources}/${state.sources.length} 来源 · ${formatInt(archived)} 已归档`}
        hint="本机 6 种 agent 的会话合计。已归档与子会话都计入。"
        exact={`${formatInt(totals.sessions)} 个会话`}
      />
      <KpiCard
        label="对话正文"
        value={payload.value}
        unit={payload.unit}
        segments={segments("payload")}
        aside={`平均 ${formatBytes(avgPayload)}/会话`}
        hint="会话正文的精确字节：所有 message.data + part.data 的 UTF-8 长度，不含数据库开销。"
        exact={`${formatInt(totals.payload_bytes)} 字节`}
      />
      <KpiCard
        label="实际落盘"
        value={store.value}
        unit={store.unit}
        segments={segments("store")}
        aside={`整库/正文 ${ratio.toFixed(1)}×`}
        hint="会话在源存储里真实占用的磁盘空间。JSONL 源为文件大小；SQLite 源按「整库体积 × 该会话正文占比」分摊，属估算。"
        exact={`${formatInt(totals.store_bytes)} 字节（SQLite 源为估算）`}
      />
      <KpiCard
        label="工作区占用"
        value={workspace.value}
        unit={workspace.unit}
        segments={segments("workspace")}
        aside={`${formatInt(measuredDirs)} 目录 · ${formatInt(sharedSessions)} 共享`}
        hint="会话工作区目录的递归大小。同一绝对路径只由一个会话计入，其余标记为共享，因此合计不与明细矛盾。"
        exact={`${formatInt(totals.workspace_bytes)} 字节`}
      />
    </section>
  );
}

export function KpiCardsSkeleton() {
  return (
    <div className="grid grid-cols-1 gap-px border border-border bg-border sm:grid-cols-2 xl:grid-cols-4">
      {[0, 1, 2, 3].map((index) => (
        <div key={index} className="bg-panel px-3.5 pt-2.5 pb-2">
          <div className="flex items-center">
            <span className="h-2.5 w-16 animate-pulse rounded-sm bg-panel-2" />
            <span className="ml-auto h-2.5 w-20 animate-pulse rounded-sm bg-panel-2" />
          </div>
          <div className="mt-2 h-6 w-24 animate-pulse rounded-sm bg-panel-2" />
          <div className="mt-3 h-[5px] w-full animate-pulse rounded-sm bg-panel-2" />
          <div className="mt-1.5 h-2.5 w-28 animate-pulse rounded-sm bg-panel-2" />
        </div>
      ))}
    </div>
  );
}
