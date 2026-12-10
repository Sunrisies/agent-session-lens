import type * as React from "react";
import { cn } from "@/lib/utils";

function Input({ className, type, ...props }: React.ComponentProps<"input">) {
  return (
    <input
      type={type}
      data-slot="input"
      className={cn(
        "flex h-7 w-full min-w-0 rounded-sm border border-border bg-background px-2 py-1 text-[12px] outline-none transition-colors",
        "placeholder:text-subtle selection:bg-signal selection:text-signal-foreground",
        "file:inline-flex file:border-0 file:bg-transparent file:text-[12px] file:font-medium",
        "focus-visible:border-border-strong focus-visible:ring-2 focus-visible:ring-ring/30",
        "disabled:pointer-events-none disabled:opacity-50",
        className,
      )}
      {...props}
    />
  );
}

export { Input };
