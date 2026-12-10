import { useEffect, useRef, useState } from "react";
import { Check, Copy, TriangleAlert } from "lucide-react";
import { cn } from "@/lib/utils";

type CopyState = "idle" | "copied" | "failed";

export function CopyButton({
  value,
  label,
  className,
}: {
  value: string;
  label?: string;
  className?: string;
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
        "inline-flex shrink-0 items-center gap-1 rounded-full px-1.5 py-0.5 text-[11px] transition-colors",
        state === "failed"
          ? "bg-bad/12 text-bad"
          : "bg-panel-2 text-subtle hover:bg-panel-3 hover:text-foreground",
        className,
      )}
    >
      {state === "copied" ? (
        <Check className="size-3 text-ok" />
      ) : state === "failed" ? (
        <TriangleAlert className="size-3" />
      ) : (
        <Copy className="size-3" />
      )}
      <span>{text}</span>
    </button>
  );
}
