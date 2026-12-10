import { SOURCE_IDS, sourceMeta } from "@/lib/sources";
import { formatBytes, formatDuration } from "@/lib/format";
import { StatusDot, statusText } from "@/components/source-badge";
import type { SourceSummary } from "@/types";

export function SourceStrip({ sources }: { sources: SourceSummary[] }) {
  const byId = new Map(sources.map((source) => [source.id, source]));
  const ordered = [
    ...SOURCE_IDS.map((id) => byId.get(id)).filter((s): s is SourceSummary => Boolean(s)),
    ...sources.filter((source) => !SOURCE_IDS.includes(source.id)),
  ];

  const healthy = ordered.filter((source) => source.status === "ok").length;
  const totalPayload = ordered.reduce((sum, source) => sum + source.payload_bytes, 0);

  return (
    <section aria-label="数据源状态" className="border border-border bg-panel">
      <div className="flex items-center justify-between border-b border-border px-3 py-1.5">
        <span className="font-mono text-[9.5px] tracking-[0.14em] text-subtle">数据源</span>
        <span className="font-mono text-[9.5px] text-subtle">
          <span className="tabular-nums">{healthy}</span>/{ordered.length} 正常 · 正文合计{" "}
          <span className="tabular-nums text-muted-foreground">{formatBytes(totalPayload)}</span>
        </span>
      </div>

      <div className="grid grid-cols-1 gap-px bg-border sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6">
        {ordered.map((source) => {
          const meta = sourceMeta(source.id);
          const healthySource = source.status === "ok";
          return (
            <div
              key={source.id}
              className="min-w-0 bg-panel px-3 py-2"
              title={source.note ?? source.root}
            >
              <div className="flex items-center gap-1.5">
                <StatusDot status={source.status} />
                <span className="truncate font-mono text-[11px] text-foreground">
                  {source.label || meta.label}
                </span>
                <span className="ml-auto shrink-0 font-mono text-[10.5px] tabular-nums text-muted-foreground">
                  {source.sessions}
                </span>
              </div>

              <div className="mt-1 flex items-baseline justify-between gap-2 font-mono text-[10px]">
                <span className="tabular-nums text-foreground/85">
                  {formatBytes(source.payload_bytes)}
                </span>
                <span
                  className={
                    source.status === "error"
                      ? "text-bad"
                      : source.status === "ok"
                        ? "text-subtle"
                        : "text-subtle"
                  }
                >
                  {statusText(source.status)}
                </span>
              </div>

              <div className="mt-0.5 truncate font-mono text-[9.5px] text-subtle" title={source.root}>
                {healthySource
                  ? `${meta.kind} · ${formatDuration(source.elapsed_ms)}`
                  : source.root}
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
    <div className="border border-border bg-panel">
      <div className="h-7 border-b border-border" />
      <div className="grid grid-cols-1 gap-px bg-border sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6">
        {SOURCE_IDS.map((id) => (
          <div key={id} className="bg-panel px-3 py-2">
            <div className="h-2.5 w-20 animate-pulse rounded-sm bg-panel-2" />
            <div className="mt-2 h-2.5 w-14 animate-pulse rounded-sm bg-panel-2" />
            <div className="mt-1.5 h-2 w-24 animate-pulse rounded-sm bg-panel-2" />
          </div>
        ))}
      </div>
    </div>
  );
}
