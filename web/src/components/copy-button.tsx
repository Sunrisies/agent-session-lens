import { useEffect, useRef, useState } from "react";
import { Check, Copy, TriangleAlert } from "lucide-react";
import { cn } from "@/lib/utils";

type CopyState = "idle" | "copied" | "failed";

export function CopyButton({
  value,
  label,
  className,
  iconOnly = false,
}: {
  value: string;
  label?: string;
  className?: string;
  iconOnly?: boolean;
}) {
  const [state, setState] = useState<CopyState>("idle");
  const timer = useRef(0);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      setState("copied");
    } catch {
      setState("failed");
    }
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setState("idle"), 1500);
  };

  const text = state === "copied" ? "已复制" : state === "failed" ? "复制失败" : (label ?? "复制");

  return (
    <button
      type="button"
      onClick={() => void copy()}
      aria-label={`${label ?? "复制"}：${value}`}
      className={cn(
        "inline-flex shrink-0 items-center gap-1 rounded-sm border px-1.5 py-px font-mono text-[9.5px] transition-colors",
        state === "failed"
          ? "border-bad/40 text-bad"
          : "border-border text-subtle hover:border-border-strong hover:text-foreground",
        className,
      )}
    >
      {state === "copied" ? (
        <Check className="size-2.5 text-ok" />
      ) : state === "failed" ? (
        <TriangleAlert className="size-2.5" />
      ) : (
        <Copy className="size-2.5" />
      )}
      {iconOnly ? <span className="sr-only">{text}</span> : <span>{text}</span>}
    </button>
  );
}
