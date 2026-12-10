import type * as React from "react";
import { cn } from "@/lib/utils";
import { sourceColor, sourceLabel, sourceSoftColor } from "@/lib/sources";
import type { SourceStatus } from "@/types";

export function SourceBadge({ id, className }: { id: string; className?: string }) {
  const color = sourceColor(id);
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 text-[11px] leading-4 whitespace-nowrap",
        className,
      )}
      style={{
        color,
        backgroundColor: sourceSoftColor(id),
        boxShadow: `inset 0 0 0 1px color-mix(in oklab, ${color} 32%, transparent)`,
      }}
    >
      <span className="size-2 shrink-0 rounded-full" style={{ backgroundColor: color }} />
      {sourceLabel(id)}
    </span>
  );
}

const STATUS_TEXT: Record<string, string> = {
  ok: "正常",
  empty: "无会话",
  missing: "未发现",
  error: "读取失败",
};

export function statusText(status: string): string {
  return STATUS_TEXT[status] ?? status;
}

export function StatusDot({ status, className }: { status: SourceStatus | string; className?: string }) {
  if (status === "ok") {
    return <span className={cn("size-2 shrink-0 rounded-full bg-ok", className)} aria-hidden />;
  }
  if (status === "error") {
    return (
      <span
        className={cn("size-2 shrink-0 rounded-full bg-bad", className)}
        style={{ boxShadow: "0 0 0 2px color-mix(in oklab, var(--bad) 22%, transparent)" }}
        aria-hidden
      />
    );
  }
  if (status === "empty") {
    return <span className={cn("size-2 shrink-0 rounded-full bg-idle", className)} aria-hidden />;
  }
  return (
    <span
      className={cn("size-2.5 shrink-0 rounded-full border border-dashed border-idle", className)}
      aria-hidden
    />
  );
}

export function Marker({
  children,
  tone = "muted",
  className,
  title,
}: {
  children: React.ReactNode;
  tone?: "muted" | "signal";
  className?: string;
  title?: string;
}) {
  return (
    <span
      title={title}
      className={cn(
        "inline-flex shrink-0 items-center rounded-full px-1.5 text-[11px] leading-4 font-medium whitespace-nowrap",
        tone === "signal"
          ? "bg-signal/15 text-signal"
          : "bg-panel-2 text-subtle",
        className,
      )}
    >
      {children}
    </span>
  );
}
