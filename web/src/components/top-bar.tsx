import { Moon, RefreshCw, Settings2, Sun } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import { formatAgo, formatClock, formatDuration, formatInt, formatTimestamp } from "@/lib/format";
import type { Theme } from "@/hooks/use-theme";
import type { LensState } from "@/types";

function HeaderStat({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <div className="flex flex-col items-end px-3" title={hint}>
      <span className="font-mono text-[9px] tracking-[0.12em] text-subtle">{label}</span>
      <span className="font-mono text-[11.5px] leading-4 tabular-nums text-foreground">{value}</span>
    </div>
  );
}

export function TopBar({
  state,
  scanning,
  refreshing,
  mock,
  theme,
  onRefresh,
  onToggleTheme,
  onOpenSettings,
}: {
  state: LensState | null;
  scanning: boolean;
  refreshing: boolean;
  mock: boolean;
  theme: Theme;
  onRefresh: () => void;
  onToggleTheme: () => void;
  onOpenSettings: () => void;
}) {
  const busy = scanning || refreshing;

  return (
    <header className="sticky top-0 z-40 border-b border-border bg-background/92 backdrop-blur-md">
      <div className="mx-auto flex h-[52px] max-w-[1680px] items-center gap-3 px-4 lg:px-6">
        <div className="flex size-6 shrink-0 items-end justify-center gap-[2px] border border-border bg-panel pb-[6px]">
          <span className="block h-[5px] w-[2px] bg-signal" />
          <span className="block h-[9px] w-[2px] bg-signal/70" />
          <span className="block h-[7px] w-[2px] bg-signal/45" />
        </div>

        <div className="flex min-w-0 items-baseline gap-2">
          <h1 className="truncate text-[13px] font-semibold tracking-tight">Agent 会话总览</h1>
          <span className="hidden font-mono text-[9px] tracking-[0.16em] text-subtle uppercase sm:inline">
            local · read-only
          </span>
        </div>

        {mock ? (
          <Tooltip>
            <TooltipTrigger asChild>
              <span className="shrink-0 cursor-help rounded-sm border border-dashed border-signal/50 px-1 py-px font-mono text-[9px] tracking-wider text-signal uppercase">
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
            <span className="mr-3 hidden items-center gap-1.5 border border-signal/35 bg-signal/10 px-2 py-[3px] font-mono text-[9.5px] tracking-wide text-signal sm:flex">
              <span className="size-1.5 rounded-full bg-signal pulse-dot" />
              正在扫描…
            </span>
          ) : null}

          <div className="hidden items-center divide-x divide-border md:flex">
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
