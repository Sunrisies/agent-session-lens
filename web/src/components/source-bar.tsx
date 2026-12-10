import { useState } from "react";
import { cn } from "@/lib/utils";
import { sourceColor, sourceLabel } from "@/lib/sources";
import { formatBytes, formatInt, formatPercent, formatTokens } from "@/lib/format";

export type Segment = { id: string; value: number };
export type SegmentUnit = "bytes" | "count" | "tokens";

function formatValue(value: number, unit: SegmentUnit): string {
  if (unit === "count") return `${formatInt(value)} 个`;
  if (unit === "tokens") return formatTokens(value);
  return formatBytes(value);
}

/**
 * 按占比切分的堆叠条。悬停某一段时，下方文字切换为该来源的具体贡献，
 * 同时保留 title 作为原生兜底提示。
 */
export function SourceBar({
  segments,
  className,
  height = 8,
  unit = "bytes",
  footer = true,
}: {
  segments: Segment[];
  className?: string;
  height?: number;
  unit?: SegmentUnit;
  footer?: boolean;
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
        className="flex w-full items-stretch gap-[2px] overflow-hidden rounded-full bg-sunken"
        style={{ height }}
        onMouseLeave={() => setHovered(null)}
      >
        {visible.map((segment) => (
          <span
            key={segment.id}
            className="block h-full transition-opacity duration-150"
            style={{
              flexGrow: segment.value,
              flexBasis: 0,
              minWidth: 3,
              backgroundColor: sourceColor(segment.id),
              opacity: hovered && hovered !== segment.id ? 0.32 : 1,
            }}
            onMouseEnter={() => setHovered(segment.id)}
            title={`${sourceLabel(segment.id)} · ${formatValue(segment.value, unit)} · ${formatPercent(segment.value, total)}`}
          />
        ))}
        {visible.length === 0 ? <span className="block h-full w-full bg-panel-3" /> : null}
      </div>

      {footer ? (
        <div className="mt-1.5 flex h-5 items-center overflow-hidden text-[11px] text-subtle">
          {active ? (
            <span className="flex min-w-0 items-center gap-1.5">
              <span
                className="size-2 shrink-0 rounded-full"
                style={{ backgroundColor: sourceColor(active.id) }}
              />
              <span className="truncate text-muted-foreground">{sourceLabel(active.id)}</span>
              <span className="tnum shrink-0 font-medium text-foreground">
                {formatValue(active.value, unit)}
              </span>
              <span className="tnum shrink-0">{formatPercent(active.value, total)}</span>
            </span>
          ) : top ? (
            <span className="flex min-w-0 items-center gap-1.5">
              <span
                className="size-2 shrink-0 rounded-full"
                style={{ backgroundColor: sourceColor(top.id) }}
              />
              <span className="truncate text-muted-foreground">{sourceLabel(top.id)}</span>
              <span className="tnum shrink-0 font-medium text-foreground">
                {formatValue(top.value, unit)}
              </span>
              <span className="tnum shrink-0">{formatPercent(top.value, total)}</span>
            </span>
          ) : (
            <span>暂无数据</span>
          )}
        </div>
      ) : null}
    </div>
  );
}
