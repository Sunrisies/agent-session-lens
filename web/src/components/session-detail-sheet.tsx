import type * as React from "react";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { Marker, SourceBadge } from "@/components/source-badge";
import { CopyButton } from "@/components/copy-button";
import { isSqliteSource, sourceColor } from "@/lib/sources";
import {
  formatAgo,
  formatBytes,
  formatDateTime,
  formatInt,
  formatPercent,
  formatTimestamp,
  percentOf,
} from "@/lib/format";
import type { SessionRecord } from "@/types";

const PART_LABELS: Array<{ key: keyof SessionRecord["breakdown"]; label: string }> = [
  { key: "tool", label: "工具调用" },
  { key: "text", label: "文本" },
  { key: "reasoning", label: "推理" },
  { key: "file", label: "文件" },
  { key: "other", label: "其它" },
];

function workspaceStateLabel(state: string): string {
  switch (state) {
    case "measured":
      return "工作区已实测";
    case "shared":
      return "工作区与其它会话共享";
    case "denied":
      return "工作区未统计";
    case "pending":
      return "工作区待测量";
    default:
      return state;
  }
}

function Section({
  title,
  hint,
  children,
}: {
  title: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="border-b border-border">
      <div className="flex items-baseline justify-between gap-2 px-4 pt-3 pb-1.5">
        <h3 className="font-mono text-[9.5px] tracking-[0.14em] text-subtle">{title}</h3>
        {hint ? <span className="font-mono text-[9px] text-subtle">{hint}</span> : null}
      </div>
      <div className="px-4 pb-3">{children}</div>
    </div>
  );
}

function VolumeRow({
  label,
  value,
  max,
  opacity,
  color,
  exact,
  note,
  warning,
}: {
  label: string;
  value: number;
  max: number;
  opacity: number;
  color: string;
  exact: string;
  note?: string;
  warning?: string;
}) {
  return (
    <div className="py-1.5">
      <div className="flex items-baseline gap-2">
        <span className="text-[11.5px] text-muted-foreground">{label}</span>
        <span className="truncate font-mono text-[9.5px] text-subtle">{exact}</span>
        <span className="ml-auto shrink-0 font-mono text-[12px] tabular-nums text-foreground">
          {formatBytes(value)}
        </span>
      </div>
      <div className="mt-1.5 h-[4px] w-full bg-panel-2">
        <div
          className="h-full"
          style={{ width: `${percentOf(value, max)}%`, backgroundColor: color, opacity }}
        />
      </div>
      {note ? <div className="mt-1 text-[9.5px] text-subtle">{note}</div> : null}
      {warning ? (
        <div className="mt-1 border border-signal/30 bg-signal/[0.06] px-1.5 py-1 text-[9.5px] leading-snug text-signal">
          {warning}
        </div>
      ) : null}
    </div>
  );
}

function Fact({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <div className="min-w-0" title={hint}>
      <dt className="font-mono text-[9px] tracking-[0.1em] text-subtle">{label}</dt>
      <dd className="truncate font-mono text-[11px] tabular-nums text-foreground">{value}</dd>
    </div>
  );
}

function PathRow({ label, value }: { label: string; value: string | null }) {
  return (
    <div className="mt-2 first:mt-0">
      <div className="flex items-center gap-1.5">
        <span className="font-mono text-[9px] tracking-[0.1em] text-subtle">{label}</span>
        {value ? <CopyButton value={value} label="复制路径" /> : null}
      </div>
      <div className="mt-1 border border-border bg-background px-2 py-1.5 font-mono text-[10px] leading-relaxed break-all text-muted-foreground">
        {value ?? "—"}
      </div>
    </div>
  );
}

export function SessionDetailSheet({
  session,
  onClose,
}: {
  session: SessionRecord | null;
  onClose: () => void;
}) {
  const open = session !== null;
  const color = session ? sourceColor(session.source) : "var(--signal)";
  const maxVolume = session
    ? Math.max(session.payload_bytes, session.store_bytes, session.workspace_bytes)
    : 0;
  const breakdownTotal = session
    ? Object.values(session.breakdown).reduce((sum, part) => sum + part, 0)
    : 0;
  const maxPart = session
    ? Math.max(...Object.values(session.breakdown), 1)
    : 1;

  const workspaceNote =
    session?.workspace_state === "shared"
      ? "与其它会话共享同一目录，不计入总量"
      : session?.workspace_state === "denied"
        ? "没有记录工作区路径，或无权限读取、文件数超过 150 万已跳过"
        : session?.workspace_state === "pending"
          ? "尚未测量（等待扫描完成）"
          : session?.workspace_measured_at
            ? `递归统计该目录，同路径已在全局去重 · 统计于 ${formatAgo(session.workspace_measured_at)}`
            : "递归统计该目录，同路径已在全局去重";

  return (
    <Sheet open={open} onOpenChange={(next) => (next ? undefined : onClose())}>
      <SheetContent side="right" className="gap-0 p-0">
        {session ? (
          <>
            <div
              className="border-b border-border px-4 pt-3 pr-11 pb-3"
              style={{ boxShadow: `inset 0 2px 0 ${color}` }}
            >
              <SheetHeader className="gap-2">
                <div className="flex flex-wrap items-center gap-1.5">
                  <SourceBadge id={session.source} />
                  {session.parent_id ? (
                    <Marker title={`父会话：${session.parent_id}`}>子会话</Marker>
                  ) : null}
                  {session.archived ? <Marker>已归档</Marker> : null}
                  <span className="ml-auto font-mono text-[9px] text-subtle">
                    {formatAgo(session.updated_at)}更新
                  </span>
                </div>
                <SheetTitle className="text-[14px] leading-snug">
                  {session.title || "未命名会话"}
                </SheetTitle>
                <div className="flex items-center gap-1.5">
                  <SheetDescription className="truncate font-mono text-[9.5px]">
                    {session.id}
                  </SheetDescription>
                  <CopyButton value={session.id} label="复制 ID" />
                </div>
              </SheetHeader>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto">
              <Section title="体积构成" hint="三层口径互不重叠">
                <VolumeRow
                  label="对话正文"
                  value={session.payload_bytes}
                  max={maxVolume}
                  opacity={1}
                  color={color}
                  exact={`${formatInt(session.payload_bytes)} B`}
                  note="所有 message.data + part.data 的 UTF-8 字节"
                />
                <VolumeRow
                  label="实际落盘"
                  value={session.store_bytes}
                  max={maxVolume}
                  opacity={0.6}
                  color={color}
                  exact={`${formatInt(session.store_bytes)} B`}
                  note={
                    isSqliteSource(session.source)
                      ? "估算：整库体积 × 该会话正文占比，含 wal"
                      : "精确：承载该会话的文件大小"
                  }
                />
                <VolumeRow
                  label="工作区占用"
                  value={session.workspace_bytes}
                  max={maxVolume}
                  opacity={0.3}
                  color={color}
                  exact={`${formatInt(session.workspace_bytes)} B`}
                  note={workspaceNote}
                  warning={
                    session.workspace_state === "denied"
                      ? "目录不可读或文件过多，本次未计入总量"
                      : undefined
                  }
                />
              </Section>

              <Section
                title="正文分解"
                hint={`${formatBytes(breakdownTotal)} · 按 part 类型`}
              >
                <div className="space-y-px">
                  {PART_LABELS.map((part) => {
                    const value = session.breakdown[part.key] ?? 0;
                    return (
                      <div key={part.key} className="flex items-center gap-2 py-[3px]">
                        <span className="w-[52px] shrink-0 text-[10.5px] text-muted-foreground">
                          {part.label}
                        </span>
                        <span className="hidden w-[56px] shrink-0 font-mono text-[9px] text-subtle sm:inline">
                          {part.key}
                        </span>
                        <span className="h-[5px] min-w-0 flex-1 bg-panel-2">
                          <span
                            className="block h-full"
                            style={{
                              width: `${percentOf(value, maxPart)}%`,
                              backgroundColor: color,
                            }}
                          />
                        </span>
                        <span className="w-[58px] shrink-0 text-right font-mono text-[10px] tabular-nums text-foreground">
                          {formatBytes(value)}
                        </span>
                        <span className="w-[40px] shrink-0 text-right font-mono text-[9.5px] tabular-nums text-subtle">
                          {formatPercent(value, breakdownTotal)}
                        </span>
                      </div>
                    );
                  })}
                </div>
              </Section>

              <Section title="元数据">
                <dl className="grid grid-cols-2 gap-x-4 gap-y-2.5">
                  <Fact
                    label="创建时间"
                    value={formatDateTime(session.created_at)}
                    hint={formatTimestamp(session.created_at)}
                  />
                  <Fact
                    label="更新时间"
                    value={formatDateTime(session.updated_at)}
                    hint={formatTimestamp(session.updated_at)}
                  />
                  <Fact label="消息数" value={formatInt(session.messages)} />
                  <Fact label="parts" value={formatInt(session.parts)} />
                  <Fact
                    label="tokens"
                    value={session.tokens === null ? "—" : formatInt(session.tokens)}
                    hint={session.tokens === null ? "JSONL 源不提供 token 统计" : undefined}
                  />
                  <Fact
                    label="来源"
                    value={session.source}
                    hint={isSqliteSource(session.source) ? "SQLite 源" : "JSONL 源"}
                  />
                </dl>

                <div className="mt-3">
                  <div className="font-mono text-[9px] tracking-[0.1em] text-subtle">模型</div>
                  <div className="mt-1 flex flex-wrap gap-1">
                    {session.models.length ? (
                      session.models.map((model) => (
                        <span
                          key={model}
                          className="border border-border px-1.5 py-px font-mono text-[10px] text-muted-foreground"
                        >
                          {model}
                        </span>
                      ))
                    ) : (
                      <span className="font-mono text-[10px] text-subtle">未记录</span>
                    )}
                  </div>
                </div>
              </Section>

              <Section title="路径">
                <PathRow label="工作区" value={session.directory} />
                <PathRow label="承载文件 / 库" value={session.locator} />
              </Section>
            </div>

            <div className="flex items-center justify-between border-t border-border px-4 py-2 font-mono text-[9px] text-subtle">
              <span>只读视图 · 不会修改任何源文件</span>
              <span>{workspaceStateLabel(session.workspace_state)}</span>
            </div>
          </>
        ) : null}
      </SheetContent>
    </Sheet>
  );
}
