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
      <DialogContent className="sm:max-w-[580px]">
        <DialogHeader>
          <DialogTitle>设置</DialogTitle>
          <DialogDescription>
            只读本地视图 · 不写入任何数据源 · 版本 v{version ?? "—"}
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[68vh] overflow-y-auto">
          <div className="px-5 py-4 shadow-[inset_0_-1px_0_var(--hair)]">
            <div className="flex items-start gap-4">
              <div className="min-w-0">
                <label htmlFor="autostart-switch" className="block text-[13px] font-medium text-foreground">
                  开机自启
                </label>
                <p className="mt-1 text-[11.5px] leading-snug text-muted-foreground">
                  {autostart?.mechanism ?? "登录时自动启动"}；启动后延迟 15 秒再扫描，避开登录瞬间的磁盘争抢。
                </p>
                <p className="mt-1.5 text-[11px] text-subtle">
                  自启项名{" "}
                  <span className="font-mono text-muted-foreground">
                    {autostart?.task ?? "AgentSessionLens"}
                  </span>
                </p>
              </div>
              <div className="ml-auto flex shrink-0 items-center gap-2.5 pt-0.5">
                <span className="text-[11px] text-subtle">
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
              <div className="mt-3 rounded-md bg-bad/10 px-3 py-2">
                <div className="flex items-center gap-1.5 text-[11.5px] font-medium text-bad">
                  <TriangleAlert className="size-3.5" />
                  变更失败，后端返回：
                </div>
                <pre className="mt-1.5 max-h-28 overflow-auto text-[11.5px] leading-snug whitespace-pre-wrap text-foreground">
                  {detail}
                </pre>
              </div>
            ) : null}

            {loadError ? (
              <p className="mt-2 text-[11.5px] text-bad">读取自启状态失败：{loadError}</p>
            ) : null}
          </div>

          <div className="px-5 py-4">
            <div className="flex items-baseline justify-between gap-3">
              <h3 className="text-[11.5px] font-semibold tracking-[0.08em] text-foreground">
                数据源路径
              </h3>
              <span className="text-[11px] text-subtle">
                {scanning ? "扫描中…" : `上次扫描 ${durationMs ? formatDuration(durationMs) : "—"}`}
              </span>
            </div>

            <ul className="mt-2.5 space-y-1">
              {ordered.map((source) => {
                const meta = sourceMeta(source.id);
                return (
                  <li
                    key={source.id}
                    className="rounded-md bg-panel-2/60 px-2.5 py-2 transition-colors hover:bg-panel-2"
                  >
                    <div className="flex items-center gap-2">
                      <StatusDot status={source.status} />
                      <span className="text-[12px] font-medium text-foreground">{meta.label}</span>
                      <span className="text-[11px] text-subtle">{meta.kind}</span>
                      <span className="ml-auto text-[11px] tabular-nums text-subtle">
                        {source.sessions} 会话 · {statusText(source.status)}
                      </span>
                    </div>
                    <div
                      className="mt-1 font-mono text-[11px] leading-snug break-all text-muted-foreground"
                      title={source.root}
                    >
                      {source.root}
                    </div>
                    {source.note ? (
                      <div className="mt-1 text-[11px] text-bad">{source.note}</div>
                    ) : null}
                  </li>
                );
              })}
              {ordered.length === 0 ? (
                <li className="py-2 text-[11.5px] text-subtle">尚未拿到数据源信息</li>
              ) : null}
            </ul>
          </div>

          <div className="px-5 pb-4 text-[11.5px] leading-relaxed text-subtle">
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
