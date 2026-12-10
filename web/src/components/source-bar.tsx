import { useState } from "react";
import { cn } from "@/lib/utils";
import { sourceColor, sourceLabel } from "@/lib/sources";
import { formatBytes, formatInt, formatPercent } from "@/lib/format";

export type Segment = { id: string; value: number };
export type SegmentUnit = "bytes" | "count";

function formatValue(value: number, unit: SegmentUnit): string {
  return unit === "count" ? `${formatInt(value)} 个` : formatBytes(value);
}

/**
 * 按占比切分的细堆叠条。悬停某一段时，下方文字切换为该来源的具体贡献，
 * 同时保留 title 作为原生兜底提示。
 */
export function SourceBar({
  segments,
  className,
  height = 5,
  unit = "bytes",
}: {
  segments: Segment[];
  className?: string;
  height?: number;
  unit?: SegmentUnit;
}) {
  const [hovered, setHovered] = useState<string | null>(null);
  const visible = segments.filter((segment) => segment.value > 0);
  const total = segments.reduce((sum, segment) => sum + segment.value, 0);
  const active = hovered ? segments.find((segment) => segment.id === hovered) : undefined;
  const top = visible.length
    ? visible.reduce((best, segment) => (segment.value > best.value ? segment : best))
    : undefined;

  return (
    <div className={cn("min-w-0", className)}>
      <div
        className="flex w-full items-stretch gap-[2px]"
        style={{ height }}
        onMouseLeave={() => setHovered(null)}
      >
        {visible.map((segment) => (
          <span
            key={segment.id}
            className="block h-full rounded-[1px] transition-opacity duration-100"
            style={{
              flexGrow: segment.value,
              flexBasis: 0,
              minWidth: 2,
              backgroundColor: sourceColor(segment.id),
              opacity: hovered && hovered !== segment.id ? 0.35 : 1,
            }}
            onMouseEnter={() => setHovered(segment.id)}
            title={`${sourceLabel(segment.id)} · ${formatValue(segment.value, unit)} · ${formatPercent(segment.value, total)}`}
          />
        ))}
        {visible.length === 0 ? (
          <span className="block h-full w-full rounded-[1px] bg-panel-2" />
        ) : null}
      </div>
      <div className="mt-1 flex h-4 items-center overflow-hidden font-mono text-[10px] text-subtle">
        {active ? (
          <span className="flex min-w-0 items-center gap-1.5">
            <span
              className="size-1.5 shrink-0 rounded-full"
              style={{ backgroundColor: sourceColor(active.id) }}
            />
            <span className="truncate text-muted-foreground">{sourceLabel(active.id)}</span>
            <span className="tnum shrink-0 text-foreground">{formatValue(active.value, unit)}</span>
            <span className="tnum shrink-0">{formatPercent(active.value, total)}</span>
          </span>
        ) : top ? (
          <span className="flex min-w-0 items-center gap-1.5">
            <span className="shrink-0">最大</span>
            <span className="truncate text-muted-foreground">{sourceLabel(top.id)}</span>
            <span className="tnum shrink-0 text-foreground">{formatValue(top.value, unit)}</span>
          </span>
        ) : (
          <span>暂无数据</span>
        )}
      </div>
    </div>
  );
}
