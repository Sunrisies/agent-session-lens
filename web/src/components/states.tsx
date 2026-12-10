import { RefreshCw, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { KpiCardsSkeleton } from "@/components/kpi-cards";
import { SourceStripSkeleton } from "@/components/source-strip";

export function BootSkeleton() {
  return (
    <div className="space-y-2.5">
      <KpiCardsSkeleton />
      <SourceStripSkeleton />
      <div className="border border-border bg-panel">
        <div className="flex items-center gap-2 border-b border-border px-3 py-2">
          <span className="h-7 w-[260px] animate-pulse rounded-sm bg-panel-2" />
          {[0, 1, 2, 3].map((index) => (
            <span key={index} className="h-6 w-16 animate-pulse rounded-sm bg-panel-2" />
          ))}
        </div>
        <div className="divide-y divide-border/60">
          {Array.from({ length: 12 }).map((_, index) => (
            <div key={index} className="flex items-center gap-3 px-3 py-[9px]">
              <span className="h-3.5 w-[72px] animate-pulse rounded-sm bg-panel-2" />
              <span
                className="h-3 animate-pulse rounded-sm bg-panel-2"
                style={{ width: `${28 + ((index * 13) % 34)}%` }}
              />
              <span className="ml-auto h-3 w-[64px] animate-pulse rounded-sm bg-panel-2" />
              <span className="h-3 w-[78px] animate-pulse rounded-sm bg-panel-2" />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

export function FatalError({ message, onRetry }: { message: string | null; onRetry: () => void }) {
  return (
    <div className="mt-10 flex justify-center">
      <div className="w-full max-w-[520px] border border-bad/30 bg-panel">
        <div className="flex items-center gap-2 border-b border-border px-4 py-2.5">
          <TriangleAlert className="size-3.5 text-bad" />
          <h2 className="text-[12.5px] font-medium">无法连接本地服务</h2>
        </div>
        <div className="space-y-2 px-4 py-3">
          <p className="font-mono text-[10.5px] leading-relaxed break-all text-muted-foreground">
            {message ?? "GET /api/state 没有返回可用数据"}
          </p>
          <p className="text-[11px] leading-relaxed text-subtle">
            请确认 agent-session-lens 正在运行（默认监听 127.0.0.1:7878）。本页面只读取它暴露的本地接口。
          </p>
        </div>
        <div className="border-t border-border px-4 py-2.5">
          <Button variant="outline" size="sm" onClick={onRetry}>
            <RefreshCw />
            重试
          </Button>
        </div>
      </div>
    </div>
  );
}

export function ConnectionBanner({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="flex items-center gap-2 border border-bad/30 bg-bad/[0.06] px-3 py-1.5">
      <TriangleAlert className="size-3 shrink-0 text-bad" />
      <span className="shrink-0 text-[11px] text-foreground">与本地服务连接中断</span>
      <span className="truncate font-mono text-[10px] text-subtle">{message}</span>
      <Button variant="ghost" size="xs" className="ml-auto shrink-0" onClick={onRetry}>
        重试
      </Button>
    </div>
  );
}

export function WarningsNote({ warnings }: { warnings: string[] }) {
  if (warnings.length === 0) return null;
  return (
    <details className="group border border-signal/25 bg-signal/[0.04] px-3 py-1.5 open:pb-2">
      <summary className="flex cursor-pointer list-none items-center gap-1.5 font-mono text-[10px] text-signal">
        <TriangleAlert className="size-3" />
        {warnings.length} 条扫描警告
        <span className="text-subtle group-open:hidden">· 展开</span>
      </summary>
      <ul className="mt-1.5 space-y-1 border-t border-signal/15 pt-1.5">
        {warnings.map((warning) => (
          <li key={warning} className="font-mono text-[10px] leading-relaxed text-muted-foreground">
            {warning}
          </li>
        ))}
      </ul>
    </details>
  );
}
