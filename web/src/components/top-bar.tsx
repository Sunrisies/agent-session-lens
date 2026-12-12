import { Moon, RefreshCw, Settings2, Sun } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import { formatAgo, formatClock, formatDuration, formatInt, formatTimestamp } from "@/lib/format";
import type { Theme } from "@/hooks/use-theme";
import type { LensState, ScanProgress } from "@/types";

function HeaderStat({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <div className="flex flex-col items-end px-3" title={hint}>
      <span className="text-[11px] tracking-[0.06em] text-subtle">{label}</span>
      <span className="text-[12.5px] leading-4 font-medium tabular-nums text-foreground">{value}</span>
    </div>
  );
}

export function TopBar({
  state,
  scanning,
  refreshing,
  progress,
  mock,
  theme,
  onRefresh,
  onToggleTheme,
  onOpenSettings,
}: {
  state: LensState | null;
  scanning: boolean;
  refreshing: boolean;
  progress: ScanProgress | null;
  mock: boolean;
  theme: Theme;
  onRefresh: () => void;
  onToggleTheme: () => void;
  onOpenSettings: () => void;
}) {
  const busy = scanning || refreshing;

  return (
    <header className="sticky top-0 z-40 bg-background/92 shadow-[inset_0_-1px_0_var(--hair)] backdrop-blur-md">
      <div className="mx-auto flex h-[52px] max-w-[1680px] items-center gap-3 px-4 lg:px-6">
        <div className="flex size-7 shrink-0 items-end justify-center gap-[2.5px] rounded-md bg-panel pb-[7px] shadow-elev1">
          <span className="block h-[6px] w-[2.5px] rounded-full bg-signal" />
          <span className="block h-[10px] w-[2.5px] rounded-full bg-signal/70" />
          <span className="block h-[8px] w-[2.5px] rounded-full bg-signal/45" />
        </div>

        <div className="flex min-w-0 items-baseline gap-2">
          <h1 className="truncate text-[16px] font-semibold tracking-tight">Agent 会话总览</h1>
          <span className="hidden text-[11px] tracking-[0.08em] text-subtle sm:inline">
            本地 · 只读
          </span>
        </div>

        {mock ? (
          <Tooltip>
            <TooltipTrigger asChild>
              <span className="shrink-0 cursor-help rounded-full bg-signal/15 px-2 py-0.5 text-[11px] font-medium text-signal">
                dev mock
              </span>
            </TooltipTrigger>
            <TooltipContent>
              后端未连接，当前展示的是 DEV 环境兜底假数据。生产构建不会包含它。
            </TooltipContent>
          </Tooltip>
        ) : null}

        <div className="ml-auto flex items-center">
          {scanning ? (
            <span
              className="mr-3 flex items-center gap-2 rounded-full bg-signal/12 px-2.5 py-1 text-[11px] font-medium text-signal"
              title={progress?.stage ?? "正在扫描"}
            >
              <span className="size-1.5 shrink-0 rounded-full bg-signal pulse-dot" />
              <span className="tnum shrink-0">{progress?.percent ?? 0}%</span>
              <span className="hidden max-w-[240px] truncate lg:inline">
                {progress?.stage ?? "正在扫描…"}
              </span>
              <span className="relative h-1 w-16 overflow-hidden rounded-full bg-signal/20 sm:block">
                <span
                  className="absolute inset-y-0 left-0 rounded-full bg-signal transition-[width] duration-700 ease-out"
                  style={{ width: `${progress?.percent ?? 0}%` }}
                />
              </span>
            </span>
          ) : null}

          <div className="hidden items-center divide-x divide-hair md:flex">
            <HeaderStat
              label="会话"
              value={state ? formatInt(state.totals.sessions) : "—"}
              hint="全部来源的会话总数"
            />
            <HeaderStat
              label="扫描耗时"
              value={state ? formatDuration(state.duration_ms) : "—"}
              hint="上一次扫描的总耗时"
            />
            <HeaderStat
              label="上次扫描"
              value={state ? formatClock(state.scanned_at) : "—"}
              hint={state ? formatTimestamp(state.scanned_at) : undefined}
            />
          </div>

          <div className="ml-2 flex items-center gap-1">
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant="ghost"
                  size="icon"
                  onClick={onRefresh}
                  disabled={busy}
                  aria-label="重新扫描"
                  className="text-muted-foreground"
                >
                  <RefreshCw className={cn("size-3.5", busy && "animate-spin")} />
                </Button>
              </TooltipTrigger>
              <TooltipContent>
                {busy
                  ? "扫描进行中，完成后表格会自动更新"
                  : state
                    ? `重新扫描（上次 ${formatAgo(state.scanned_at)}）`
                    : "重新扫描"}
              </TooltipContent>
            </Tooltip>

            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant="ghost"
                  size="icon"
                  onClick={onToggleTheme}
                  aria-label={theme === "dark" ? "切换到浅色主题" : "切换到深色主题"}
                  className="text-muted-foreground"
                >
                  {theme === "dark" ? <Sun className="size-3.5" /> : <Moon className="size-3.5" />}
                </Button>
              </TooltipTrigger>
              <TooltipContent>{theme === "dark" ? "浅色主题" : "深色主题"}</TooltipContent>
            </Tooltip>

            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant="ghost"
                  size="icon"
                  onClick={onOpenSettings}
                  aria-label="设置"
                  className="text-muted-foreground"
                >
                  <Settings2 className="size-3.5" />
                </Button>
              </TooltipTrigger>
              <TooltipContent>设置与数据源</TooltipContent>
            </Tooltip>
          </div>
        </div>
      </div>
    </header>
  );
}
