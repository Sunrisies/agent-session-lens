import { useMemo, useState } from "react";
import { TopBar } from "@/components/top-bar";
import { KpiCards } from "@/components/kpi-cards";
import { SourceStrip } from "@/components/source-strip";
import { SessionTable } from "@/components/session-table";
import { SessionDetailSheet } from "@/components/session-detail-sheet";
import { SettingsDialog } from "@/components/settings-dialog";
import { BootSkeleton, ConnectionBanner, FatalError, WarningsNote } from "@/components/states";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useLensState } from "@/hooks/use-lens-state";
import { useTheme } from "@/hooks/use-theme";
import { formatBytes, formatDuration, formatInt } from "@/lib/format";
import type { SessionRecord } from "@/types";

export default function App() {
  const { state, error, booting, refreshing, mock, retry, rescan } = useLensState();
  const { theme, toggle } = useTheme();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [selectedKey, setSelectedKey] = useState<string | null>(null);

  const scanning = Boolean(state?.scanning);

  const selected = useMemo<SessionRecord | null>(() => {
    if (!selectedKey || !state) return null;
    return state.sessions.find((s) => `${s.source}:${s.id}` === selectedKey) ?? null;
  }, [selectedKey, state]);

  return (
    <TooltipProvider>
      <div className="flex min-h-screen flex-col bg-background">
        <TopBar
          state={state}
          scanning={scanning}
          refreshing={refreshing}
          mock={mock}
          theme={theme}
          onRefresh={rescan}
          onToggleTheme={toggle}
          onOpenSettings={() => setSettingsOpen(true)}
        />

        <main className="mx-auto w-full max-w-[1680px] flex-1 px-4 pt-2.5 pb-8 lg:px-6">
          {state && error ? (
            <div className="mb-2.5">
              <ConnectionBanner message={error} onRetry={retry} />
            </div>
          ) : null}

          {state ? (
            <div className="space-y-2.5">
              <KpiCards state={state} />
              <SourceStrip sources={state.sources} />
              <SessionTable
                sessions={state.sessions}
                scanning={scanning}
                selectedId={selected?.id ?? null}
                onSelect={(session) => setSelectedKey(`${session.source}:${session.id}`)}
              />
              <WarningsNote warnings={state.warnings} />

              <footer className="flex flex-wrap items-center gap-x-3 gap-y-1 pt-0.5 font-mono text-[9px] text-subtle">
                <span className="tabular-nums">v{state.version}</span>
                <span className="text-border-strong">|</span>
                <span className="tabular-nums">
                  {formatInt(state.totals.sessions)} 会话 · 正文{" "}
                  {formatBytes(state.totals.payload_bytes)} · 落盘{" "}
                  {formatBytes(state.totals.store_bytes)} · 工作区{" "}
                  {formatBytes(state.totals.workspace_bytes)}
                </span>
                <span className="text-border-strong">|</span>
                <span className="tabular-nums">扫描 {formatDuration(state.duration_ms)}</span>
                <span className="ml-auto">只读 · 本地 · 无网络请求</span>
              </footer>
            </div>
          ) : booting ? (
            <BootSkeleton />
          ) : (
            <FatalError message={error} onRetry={retry} />
          )}
        </main>

        <SessionDetailSheet session={selected} onClose={() => setSelectedKey(null)} />

        <SettingsDialog
          open={settingsOpen}
          onOpenChange={setSettingsOpen}
          sources={state?.sources ?? []}
          version={state?.version ?? null}
          durationMs={state?.duration_ms ?? null}
          scanning={scanning}
          mock={mock}
        />
      </div>
    </TooltipProvider>
  );
}
