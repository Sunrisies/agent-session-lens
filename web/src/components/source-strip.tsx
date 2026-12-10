import { SOURCE_IDS, sourceMeta } from "@/lib/sources";
import { formatBytes, formatDuration, formatPercent, formatTokens } from "@/lib/format";
import { StatusDot } from "@/components/source-badge";
import { cn } from "@/lib/utils";
import type { SourceSummary } from "@/types";

export function SourceStrip({ sources }: { sources: SourceSummary[] }) {
  const byId = new Map(sources.map((source) => [source.id, source]));
  const ordered = [
    ...SOURCE_IDS.map((id) => byId.get(id)).filter((s): s is SourceSummary => Boolean(s)),
    ...sources.filter((source) => !SOURCE_IDS.includes(source.id)),
  ];

  const healthy = ordered.filter((source) => source.status === "ok").length;
  const totalPayload = ordered.reduce((sum, source) => sum + source.payload_bytes, 0);
  const totalTokens = ordered.reduce((sum, source) => sum + (source.tokens ?? 0), 0);

  return (
    <section aria-label="数据源状态" className="rounded-lg bg-panel shadow-elev1">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 px-4 pt-3 pb-2.5">
        <h2 className="text-[12.5px] font-medium tracking-[0.02em] text-foreground">数据源</h2>
        <span className="text-[11px] text-subtle">
          <span className="tnum">{healthy}</span>/{ordered.length} 正常
        </span>
        <span className="ml-auto flex items-center gap-3 text-[11px] text-subtle">
          <span>
            正文合计{" "}
            <span className="tnum font-medium text-muted-foreground">{formatBytes(totalPayload)}</span>
          </span>
          <span className="text-border-strong">·</span>
          <span>
            Token 合计{" "}
            <span className="tnum font-medium text-muted-foreground">{formatTokens(totalTokens)}</span>
          </span>
        </span>
      </div>

      <div className="grid grid-cols-1 gap-2 px-3 pb-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6">
        {ordered.map((source) => {
          const meta = sourceMeta(source.id);
          const healthySource = source.status === "ok";
          const share = formatPercent(source.payload_bytes, totalPayload);
          return (
            <div
              key={source.id}
              className={cn(
                "min-w-0 rounded-md bg-panel-2/60 px-2.5 py-2 transition-colors",
                "hover:bg-panel-2",
              )}
              title={source.note ?? source.root}
            >
              <div className="flex items-center gap-1.5">
                <StatusDot status={source.status} />
                <span className="truncate text-[11.5px] font-medium text-foreground">
                  {meta.label}
                </span>
                <span className="ml-auto shrink-0 text-[12.5px] font-medium tabular-nums text-foreground">
                  {source.sessions}
                </span>
              </div>

              <div className="mt-1 flex items-baseline gap-1.5 text-[11px]">
                <span className="tnum text-muted-foreground">{formatBytes(source.payload_bytes)}</span>
                <span className="tnum text-subtle">{share}</span>
                {source.tokens > 0 ? (
                  <span className="tnum ml-auto shrink-0 text-signal/90">
                    {formatTokens(source.tokens)} token
                  </span>
                ) : null}
              </div>

              <div className="mt-0.5 truncate text-[11px] text-subtle" title={source.root}>
                {healthySource ? `${meta.kind} · ${formatDuration(source.elapsed_ms)}` : source.root}
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}

export function SourceStripSkeleton() {
  return (
    <div className="rounded-lg bg-panel shadow-elev1">
      <div className="flex items-center gap-3 px-4 pt-3 pb-2.5">
        <span className="h-3.5 w-16 animate-pulse rounded-sm bg-panel-2" />
        <span className="ml-auto h-3 w-40 animate-pulse rounded-sm bg-panel-2" />
      </div>
      <div className="grid grid-cols-1 gap-2 px-3 pb-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6">
        {SOURCE_IDS.map((id) => (
          <div key={id} className="rounded-md bg-panel-2/60 px-2.5 py-2">
            <div className="h-3.5 w-20 animate-pulse rounded-sm bg-panel-3" />
            <div className="mt-1.5 h-3 w-14 animate-pulse rounded-sm bg-panel-3" />
            <div className="mt-1 h-3 w-24 animate-pulse rounded-sm bg-panel-3" />
          </div>
        ))}
      </div>
    </div>
  );
}
