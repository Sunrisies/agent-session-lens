import { useEffect, useState } from "react";
import { TriangleAlert } from "lucide-react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { StatusDot, statusText } from "@/components/source-badge";
import { describeError, fetchAutostart, saveAutostart } from "@/lib/api";
import { SOURCE_IDS, sourceMeta } from "@/lib/sources";
import { formatDuration } from "@/lib/format";
import type { AutostartState, SourceSummary } from "@/types";

export function SettingsDialog({
  open,
  onOpenChange,
  sources,
  version,
  durationMs,
  scanning,
  mock,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  sources: SourceSummary[];
  version: number | null;
  durationMs: number | null;
  scanning: boolean;
  mock: boolean;
}) {
  const [autostart, setAutostart] = useState<AutostartState | null>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  /** 后端返回的 detail 原文，或请求本身抛出的错误 */
  const [detail, setDetail] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    fetchAutostart()
      .then((result) => {
        if (!cancelled) setAutostart(result);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setLoadError(describeError(cause));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open]);

  const toggleAutostart = async (next: boolean) => {
    setSaving(true);
    setDetail(null);
    try {
      const result = await saveAutostart(next);
      setAutostart(result);
      if (result.detail) {
        setDetail(result.detail);
      } else if (result.enabled !== next) {
        setDetail(
          `后端未确认变更：期望${next ? "启用" : "停用"}，实际为${result.enabled ? "启用" : "停用"}`,
        );
      }
    } catch (cause) {
      setDetail(describeError(cause));
    } finally {
      setSaving(false);
    }
  };

  const ordered = [
    ...SOURCE_IDS.map((id) => sources.find((source) => source.id === id)).filter(
      (source): source is SourceSummary => Boolean(source),
    ),
    ...sources.filter((source) => !SOURCE_IDS.includes(source.id)),
  ];

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-[560px]">
        <DialogHeader>
          <DialogTitle>设置</DialogTitle>
          <DialogDescription>
            只读本地视图 · 不写入任何数据源 · 版本 v{version ?? "—"}
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[68vh] overflow-y-auto">
          <div className="border-b border-border px-4 py-3">
            <div className="flex items-start gap-3">
              <div className="min-w-0">
                <label
                  htmlFor="autostart-switch"
                  className="block text-[12px] font-medium text-foreground"
                >
                  开机自启
                </label>
                <p className="mt-0.5 text-[10.5px] leading-snug text-muted-foreground">
                  登录时通过 HKCU 的 Run 键自动启动，启动后延迟 15 秒再扫描，避开登录瞬间的磁盘争抢。
                </p>
                <p className="mt-1 font-mono text-[9.5px] text-subtle">
                  注册表值名 {autostart?.task ?? "AgentSessionLens"}
                </p>
              </div>
              <div className="ml-auto flex shrink-0 items-center gap-2 pt-0.5">
                <span className="font-mono text-[9.5px] text-subtle">
                  {loading ? "读取中" : autostart?.enabled ? "已启用" : "未启用"}
                </span>
                <Switch
                  id="autostart-switch"
                  checked={Boolean(autostart?.enabled)}
                  disabled={loading || saving || !autostart}
                  onCheckedChange={(next) => void toggleAutostart(next)}
                  aria-label="开机自启"
                />
              </div>
            </div>

            {detail ? (
              <div className="mt-2 border border-bad/35 bg-bad/[0.07] px-2 py-1.5">
                <div className="flex items-center gap-1.5 font-mono text-[9.5px] text-bad">
                  <TriangleAlert className="size-3" />
                  变更失败，后端返回：
                </div>
                <pre className="mt-1 max-h-28 overflow-auto font-mono text-[10px] leading-snug whitespace-pre-wrap text-foreground">
                  {detail}
                </pre>
              </div>
            ) : null}

            {loadError ? (
              <p className="mt-2 font-mono text-[10px] text-bad">读取自启状态失败：{loadError}</p>
            ) : null}
          </div>

          <div className="px-4 py-3">
            <div className="flex items-baseline justify-between">
              <span className="font-mono text-[9.5px] tracking-[0.14em] text-subtle">
                数据源路径
              </span>
              <span className="font-mono text-[9px] text-subtle">
                {scanning ? "扫描中…" : `上次扫描 ${durationMs ? formatDuration(durationMs) : "—"}`}
              </span>
            </div>

            <ul className="mt-1.5 space-y-px">
              {ordered.map((source) => {
                const meta = sourceMeta(source.id);
                return (
                  <li key={source.id} className="bg-panel py-1.5">
                    <div className="flex items-center gap-1.5">
                      <StatusDot status={source.status} />
                      <span className="font-mono text-[10.5px] text-foreground">{source.label}</span>
                      <span className="font-mono text-[9px] text-subtle">{meta.kind}</span>
                      <span className="ml-auto font-mono text-[9.5px] tabular-nums text-subtle">
                        {source.sessions} 会话 · {statusText(source.status)}
                      </span>
                    </div>
                    <div
                      className="mt-0.5 font-mono text-[9.5px] leading-snug break-all text-muted-foreground"
                      title={source.root}
                    >
                      {source.root}
                    </div>
                    {source.note ? (
                      <div className="mt-0.5 font-mono text-[9px] text-bad/90">{source.note}</div>
                    ) : null}
                  </li>
                );
              })}
              {ordered.length === 0 ? (
                <li className="py-2 font-mono text-[10px] text-subtle">尚未拿到数据源信息</li>
              ) : null}
            </ul>
          </div>

          <div className="border-t border-border px-4 py-2.5 text-[9.5px] leading-relaxed text-subtle">
            所有数据均从本机读取，不联网。SQLite 源以只读模式打开，工作区体积为递归统计，
            同一目录只计一次。{mock ? " 当前为 DEV mock 数据。" : ""}
          </div>
        </div>

        <DialogFooter>
          <Button variant="outline" size="sm" onClick={() => onOpenChange(false)}>
            关闭
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
