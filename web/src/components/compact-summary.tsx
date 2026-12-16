import { useState } from "react";
import { ChevronDown } from "lucide-react";
import { cn } from "@/lib/utils";
import { formatBytes, formatInt, formatTokens } from "@/lib/format";
import { KpiCards } from "@/components/kpi-cards";
import { SourceStrip } from "@/components/source-strip";
import type { LensState } from "@/types";

/** 一行紧凑总览：五个关键数字平铺，详情（KPI 卡 + 数据源）默认收起。 */
export function CompactSummary({ state }: { state: LensState }) {
  const [expanded, setExpanded] = useState(false);
  const t = state.totals;
  const items = [
    { label: "会话", value: formatInt(t.sessions) },
    { label: "正文", value: formatBytes(t.payload_bytes) },
    { label: "落盘", value: formatBytes(t.store_bytes) },
    { label: "工作区", value: formatBytes(t.workspace_bytes) },
    { label: "tokens", value: formatTokens(t.tokens) },
  ];

  return (
    <div className="space-y-2">
      <div className="flex flex-wrap items-stretch divide-x divide-hair rounded-lg bg-panel shadow-elev1">
        {items.map((item) => (
          <div key={item.label} className="flex min-w-[104px] flex-1 flex-col justify-center px-3.5 py-2">
            <span className="text-[10.5px] tracking-[0.06em] text-subtle">{item.label}</span>
            <span className="mt-0.5 font-mono text-[16px] leading-5 font-semibold tabular-nums text-foreground">
              {item.value}
            </span>
          </div>
        ))}
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          aria-expanded={expanded}
          className="flex items-center gap-1.5 px-3 text-[11px] text-muted-foreground transition-colors hover:bg-panel-2 hover:text-foreground"
        >
          {expanded ? "收起明细" : "明细"}
          <ChevronDown
            className={cn("size-3.5 transition-transform duration-200", expanded && "rotate-180")}
          />
        </button>
      </div>

      {expanded ? (
        <div className="space-y-2.5">
          <KpiCards state={state} />
          <SourceStrip sources={state.sources} />
        </div>
      ) : null}
    </div>
  );
}
