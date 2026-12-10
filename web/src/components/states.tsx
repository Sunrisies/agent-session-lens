import { RefreshCw, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { KpiCardsSkeleton } from "@/components/kpi-cards";
import { SourceStripSkeleton } from "@/components/source-strip";

export function BootSkeleton() {
  return (
    <div className="space-y-3">
      <KpiCardsSkeleton />
      <SourceStripSkeleton />
      <div className="rounded-lg bg-panel shadow-elev1">
        <div className="flex flex-wrap items-center gap-2 px-3 py-2.5">
          <span className="h-8 w-[268px] animate-pulse rounded-md bg-panel-2" />
          {[0, 1, 2, 3, 4].map((index) => (
            <span key={index} className="h-7 w-20 animate-pulse rounded-md bg-panel-2" />
          ))}
        </div>
        <div>
          {Array.from({ length: 12 }).map((_, index) => (
            <div
              key={index}
              className="flex h-[38px] items-center gap-3 px-2.5 shadow-[inset_0_-1px_0_var(--hair)]"
            >
              <span className="h-5 w-[72px] animate-pulse rounded-full bg-panel-2" />
              <span
                className="h-3.5 animate-pulse rounded-sm bg-panel-2"
                style={{ width: `${28 + ((index * 13) % 34)}%` }}
              />
              <span className="ml-auto h-3.5 w-[68px] animate-pulse rounded-sm bg-panel-2" />
              <span className="h-3.5 w-[82px] animate-pulse rounded-sm bg-panel-2" />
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
      <div className="w-full max-w-[540px] overflow-hidden rounded-lg bg-panel shadow-elev1">
        <div className="flex items-center gap-2 px-5 py-3 shadow-[inset_0_-1px_0_var(--hair)]">
          <TriangleAlert className="size-4 text-bad" />
          <h2 className="text-[14px] font-semibold">无法连接本地服务</h2>
        </div>
        <div className="space-y-2.5 px-5 py-4">
          <p className="font-mono text-[11.5px] leading-relaxed break-all text-muted-foreground">
            {message ?? "GET /api/state 没有返回可用数据"}
          </p>
          <p className="text-[12px] leading-relaxed text-subtle">
            请确认 agent-session-lens 正在运行（默认监听 127.0.0.1:7878）。本页面只读取它暴露的本地接口。
          </p>
        </div>
        <div className="px-5 py-3 shadow-[inset_0_1px_0_var(--hair)]">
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
    <div className="flex items-center gap-2.5 rounded-lg bg-bad/10 px-3.5 py-2">
      <TriangleAlert className="size-4 shrink-0 text-bad" />
      <span className="shrink-0 text-[12px] font-medium text-foreground">与本地服务连接中断</span>
      <span className="truncate font-mono text-[11px] text-muted-foreground">{message}</span>
      <Button variant="ghost" size="xs" className="ml-auto shrink-0" onClick={onRetry}>
        重试
      </Button>
    </div>
  );
}

export function WarningsNote({ warnings }: { warnings: string[] }) {
  if (warnings.length === 0) return null;
  return (
    <details className="group rounded-lg bg-signal/[0.07] px-3.5 py-2 open:pb-2.5">
      <summary className="flex cursor-pointer list-none items-center gap-2 text-[12px] font-medium text-signal">
        <TriangleAlert className="size-3.5" />
        {warnings.length} 条扫描警告
        <span className="text-subtle group-open:hidden">· 展开</span>
      </summary>
      <ul className="mt-2 space-y-1 shadow-[inset_0_1px_0_var(--hair)] pt-2">
        {warnings.map((warning) => (
          <li key={warning} className="text-[11.5px] leading-relaxed text-muted-foreground">
            {warning}
          </li>
        ))}
      </ul>
    </details>
  );
}
