import { useMemo, useState } from "react";
import { TopBar } from "@/components/top-bar";
import { KpiCards } from "@/components/kpi-cards";
import { SourceStrip } from "@/components/source-strip";
import { DeviceTabs } from "@/components/device-tabs";
import { SessionDetailSheet } from "@/components/session-detail-sheet";
import { SettingsDialog } from "@/components/settings-dialog";
import { ScanStatusBanner } from "@/components/scan-status-banner";
import { BootSkeleton, ConnectionBanner, FatalError, WarningsNote } from "@/components/states";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useLensState } from "@/hooks/use-lens-state";
import { useTheme } from "@/hooks/use-theme";
import { formatBytes, formatDuration, formatInt } from "@/lib/format";
import type { SessionRecord } from "@/types";

export default function App() {
  const { state, error, booting, refreshing, mock, progress, command, scanRequest, retry, rescan, dismissScanStatus } = useLensState();
  const { theme, toggle } = useTheme();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [activeDevice, setActiveDevice] = useState<string | null>(null);

  const scanning = Boolean(state?.scanning);

  const selected = useMemo<SessionRecord | null>(() => {
    if (!selectedKey || !state) return null;
    // merge_state 已把每条会话的 id 加上 device 前缀，全局唯一；
    // 设备详情里的会话 id 与全局快照一致，直接按 id 找即可。
    return state.sessions.find((s) => s.id === selectedKey) ?? null;
  }, [selectedKey, state]);

  return (
    <TooltipProvider>
      <div className="flex min-h-screen flex-col bg-background">
        <TopBar
          state={state}
          scanning={scanning}
          refreshing={refreshing}
          progress={progress}
          mock={mock}
          theme={theme}
          onRefresh={rescan}
          onToggleTheme={toggle}
          onOpenSettings={() => setSettingsOpen(true)}
        />

        <main className="mx-auto w-full max-w-[1680px] flex-1 px-4 pt-3 pb-10 lg:px-6">
          {state && error ? (
            <div className="mb-3">
              <ConnectionBanner message={error} onRetry={retry} />
            </div>
          ) : null}

          {state ? (
            <div className="space-y-3">
              <ScanStatusBanner
                request={scanRequest}
                command={command}
                devices={state.devices ?? []}
                onRetry={rescan}
                onDismiss={() => dismissScanStatus()}
              />
              {activeDevice ? null : <KpiCards state={state} />}
              {activeDevice ? null : <SourceStrip sources={state.sources} />}
              <DeviceTabs
                devices={state.devices ?? []}
                stateSessions={state.sessions}
                scanning={scanning}
                selectedKey={selectedKey}
                onSelect={(session) => setSelectedKey(session.id)}
                active={activeDevice}
                onActiveChange={setActiveDevice}
                command={command}
              />
              <WarningsNote warnings={state.warnings} />

              <footer className="flex flex-wrap items-center gap-x-3 gap-y-1.5 px-1 pt-1 text-[11px] text-subtle">
                <span className="tnum">v{state.version}</span>
                <span className="text-border-strong">·</span>
                <span className="tnum">
                  {formatInt(state.totals.sessions)} 会话 · 正文{" "}
                  {formatBytes(state.totals.payload_bytes)} · 落盘{" "}
                  {formatBytes(state.totals.store_bytes)} · 工作区{" "}
                  {formatBytes(state.totals.workspace_bytes)}
                </span>
                <span className="text-border-strong">·</span>
                <span className="tnum">扫描 {formatDuration(state.duration_ms)}</span>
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
