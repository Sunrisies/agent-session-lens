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
  formatBytesParts,
  formatDateTime,
  formatInt,
  formatPercent,
  formatTimestamp,
  formatTokensParts,
  percentOf,
} from "@/lib/format";
import { cn } from "@/lib/utils";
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
    <section className="px-5 py-3.5 shadow-[inset_0_-1px_0_var(--hair)] last:shadow-none">
      <header className="flex items-baseline justify-between gap-3">
        <h3 className="shrink-0 text-[11.5px] font-semibold tracking-[0.08em] text-foreground">
          {title}
        </h3>
        {hint ? (
          <span className="truncate text-right text-[11px] text-subtle" title={hint}>
            {hint}
          </span>
        ) : null}
      </header>
      <div className="mt-3">{children}</div>
    </section>
  );
}

/** 数值大字与单位分离，下面配一条 8px 占比条 */
function VolumeRow({
  label,
  value,
  max,
  opacity,
  color,
  note,
  warning,
}: {
  label: string;
  value: number;
  max: number;
  opacity: number;
  color: string;
  note: string;
  warning?: string;
}) {
  const parts = formatBytesParts(value);
  const share = percentOf(value, max);
  return (
    <div>
      <div className="flex items-baseline justify-between gap-3">
        <span className="flex items-baseline gap-1.5">
          <span className="text-[11.5px] text-muted-foreground">{label}</span>
          {share < 99.5 ? (
            <span className="text-[11px] tabular-nums text-subtle">{formatPercent(value, max)}</span>
          ) : null}
        </span>
        <span className="flex items-baseline gap-1" title={`${formatInt(value)} 字节`}>
          <span className="text-[19px] leading-none font-semibold tracking-tight tabular-nums text-foreground">
            {parts.value}
          </span>
          <span className="text-[11.5px] font-medium text-muted-foreground">{parts.unit}</span>
        </span>
      </div>
      <div className="mt-2 h-2 w-full overflow-hidden rounded-full bg-sunken">
        <div
          className="h-full rounded-full transition-[width] duration-300"
          style={{
            width: `${share}%`,
            minWidth: value > 0 ? 4 : 0,
            backgroundColor: color,
            opacity,
          }}
        />
      </div>
      <p className="mt-1.5 text-[11px] leading-snug text-subtle">{note}</p>
      {warning ? (
        <p className="mt-1.5 rounded-md bg-signal/10 px-2 py-1 text-[11px] leading-snug text-signal">
          {warning}
        </p>
      ) : null}
    </div>
  );
}

function Fact({
  label,
  value,
  hint,
  note,
}: {
  label: string;
  value: string;
  hint?: string;
  note?: string;
}) {
  return (
    <div className="min-w-0" title={hint}>
      <dt className="text-[11px] text-subtle">{label}</dt>
      <dd className="mt-0.5 truncate text-[12.5px] font-medium tabular-nums text-foreground">
        {value}
      </dd>
      {note ? <p className="mt-0.5 text-[11px] leading-snug text-subtle">{note}</p> : null}
    </div>
  );
}

function PathRow({ label, value }: { label: string; value: string | null }) {
  return (
    <div className="mt-2.5 first:mt-0">
      <div className="flex items-center gap-1.5">
        <span className="text-[11px] text-subtle">{label}</span>
        {value ? <CopyButton value={value} label="复制" /> : null}
      </div>
      <div className="mt-1 rounded-md bg-sunken px-2.5 py-2 font-mono text-[11px] leading-relaxed break-all text-muted-foreground">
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
  const maxPart = session ? Math.max(...Object.values(session.breakdown), 1) : 1;

  /** Codex 的 token 是线程结束时写下的累计值，口径与 SQLite 源不同 */
  const isThreadCumulative = session ? !isSqliteSource(session.source) && session.thread_id !== null : false;
  const tokenParts = session?.tokens ? formatTokensParts(session.tokens) : null;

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
      <SheetContent side="right" className="gap-0 p-0 sm:max-w-[548px]">
        {session ? (
          <>
            <div
              className="px-5 pt-4 pr-12 pb-4"
              style={{ boxShadow: `inset 0 3px 0 ${color}` }}
            >
              <SheetHeader className="gap-2.5">
                <div className="flex flex-wrap items-center gap-1.5">
                  <SourceBadge id={session.source} />
                  {session.parent_id ? (
                    <Marker title={`父会话：${session.parent_id}`}>子会话</Marker>
                  ) : null}
                  {session.archived ? <Marker>已归档</Marker> : null}
                  <span className="ml-auto text-[11px] text-subtle">
                    {formatAgo(session.updated_at)}更新
                  </span>
                </div>
                <SheetTitle className="text-[15.5px] leading-snug font-semibold">
                  {session.title || "未命名会话"}
                </SheetTitle>
                <div className="flex items-center gap-2">
                  <SheetDescription className="truncate font-mono text-[11px] text-subtle">
                    {session.id}
                  </SheetDescription>
                  <CopyButton value={session.id} label="复制 ID" />
                </div>
              </SheetHeader>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto">
              <Section title="体积构成" hint="条长按本会话最大一项">
                <div className="space-y-4">
                  <VolumeRow
                    label="对话正文"
                    value={session.payload_bytes}
                    max={maxVolume}
                    opacity={1}
                    color={color}
                    note="所有 message.data + part.data 的 UTF-8 字节"
                  />
                  <VolumeRow
                    label="实际落盘"
                    value={session.store_bytes}
                    max={maxVolume}
                    opacity={0.62}
                    color={color}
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
                    opacity={0.34}
                    color={color}
                    note={workspaceNote}
                    warning={
                      session.workspace_state === "denied"
                        ? "目录不可读或文件过多，本次未计入总量"
                        : undefined
                    }
                  />
                </div>
              </Section>

              <Section
                title="Token 用量"
                hint={isThreadCumulative ? "线程累计值" : isSqliteSource(session.source) ? "input + output + reasoning" : undefined}
              >
                {tokenParts ? (
                  <>
                    <div className="flex items-end justify-between gap-3">
                      <span className="flex items-baseline gap-1.5">
                        <span className="text-[26px] leading-none font-semibold tracking-tight tabular-nums text-foreground">
                          {tokenParts.value}
                        </span>
                        <span className="text-[12.5px] font-medium text-muted-foreground">
                          {tokenParts.unit}
                        </span>
                      </span>
                      <span className="text-[11px] tabular-nums text-subtle">
                        精确 {formatInt(session.tokens ?? 0)}
                      </span>
                    </div>
                    <p className="mt-2 text-[11px] leading-snug text-subtle">
                      {isThreadCumulative ? (
                        <>
                          <span className="font-medium text-muted-foreground">线程累计值</span>
                          ：Codex 在 rollout 结束时写下的线程累计 token。同一线程可能有多个
                          rollout 文件，单条会话会重复计数，总量已按 thread_id 去重。
                        </>
                      ) : isSqliteSource(session.source) ? (
                        "会话内每条 message 的 input + output + reasoning 求和。"
                      ) : session.source === "pi" ? (
                        "该来源按每条回复记录 token，本会话累计。"
                      ) : session.source === "cline" ? (
                        "该来源按每轮对话记录 prompt + completion，本会话累计。"
                      ) : (
                        "该来源不记录 token。"
                      )}
                    </p>
                    {session.thread_id ? (
                      <div className="mt-2 flex items-center gap-2 rounded-md bg-sunken px-2.5 py-1.5">
                        <span className="shrink-0 text-[11px] text-subtle">线程 ID</span>
                        <span className="truncate font-mono text-[11px] text-muted-foreground">
                          {session.thread_id}
                        </span>
                        <CopyButton value={session.thread_id} label="复制" className="ml-auto" />
                      </div>
                    ) : null}
                  </>
                ) : (
                  <div className="flex items-baseline gap-2">
                    <span className="text-[26px] leading-none font-semibold text-subtle">—</span>
                    <span className="text-[11px] leading-snug text-subtle">
                      该来源不记录 token，或这条会话没有可用的用量记录
                    </span>
                  </div>
                )}
              </Section>

              <Section title="正文分解" hint={`合计 ${formatBytes(breakdownTotal)}`}>
                <div className="space-y-2">
                  {PART_LABELS.map((part) => {
                    const value = session.breakdown[part.key] ?? 0;
                    return (
                      <div key={part.key} className="flex items-center gap-2.5">
                        <span className="w-[52px] shrink-0 text-[11.5px] text-muted-foreground">
                          {part.label}
                        </span>
                        <span className="h-2 min-w-0 flex-1 overflow-hidden rounded-full bg-sunken">
                          <span
                            className="block h-full rounded-full"
                            style={{
                              width: `${percentOf(value, maxPart)}%`,
                              backgroundColor: color,
                            }}
                          />
                        </span>
                        <span className="w-[64px] shrink-0 text-right text-[12.5px] font-medium tabular-nums text-foreground">
                          {formatBytes(value)}
                        </span>
                        <span className="w-[42px] shrink-0 text-right text-[11.5px] tabular-nums text-subtle">
                          {formatPercent(value, breakdownTotal)}
                        </span>
                      </div>
                    );
                  })}
                  <p className="text-[11px] text-subtle">
                    按 part 类型统计，五类之和等于对话正文
                  </p>
                </div>
              </Section>

              <Section title="元数据与路径">
                <dl className="grid grid-cols-2 gap-x-4 gap-y-3">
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
                    label="来源"
                    value={session.source}
                    note={isSqliteSource(session.source) ? "SQLite 源" : "JSONL 源"}
                  />
                  <Fact
                    label="工作区状态"
                    value={workspaceStateLabel(session.workspace_state)}
                    note={session.workspace_measured_at ? formatAgo(session.workspace_measured_at) : undefined}
                  />
                </dl>

                <div className="mt-3.5">
                  <div className="text-[11px] text-subtle">模型</div>
                  <div className="mt-1.5 flex flex-wrap gap-1.5">
                    {session.models.length ? (
                      session.models.map((model) => (
                        <span
                          key={model}
                          className="rounded-full bg-panel-2 px-2 py-0.5 text-[11px] text-muted-foreground"
                        >
                          {model}
                        </span>
                      ))
                    ) : (
                      <span className="text-[11px] text-subtle">未记录</span>
                    )}
                  </div>
                </div>

                <div className="mt-4">
                  <PathRow label="工作区" value={session.directory} />
                  <PathRow label="承载文件 / 库" value={session.locator} />
                </div>
              </Section>
            </div>

            <div
              className={cn(
                "flex items-center justify-between gap-3 px-5 py-2.5",
                "text-[11px] text-subtle shadow-[inset_0_1px_0_var(--hair)]",
              )}
            >
              <span>只读视图 · 不会修改任何源文件</span>
              <span className="truncate">{workspaceStateLabel(session.workspace_state)}</span>
            </div>
          </>
        ) : null}
      </SheetContent>
    </Sheet>
  );
}
