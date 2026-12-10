import type * as React from "react";
import { cn } from "@/lib/utils";

function Input({ className, type, ...props }: React.ComponentProps<"input">) {
  return (
    <input
      type={type}
      data-slot="input"
      className={cn(
        "flex h-8 w-full min-w-0 rounded-md bg-sunken px-2.5 py-1 text-[12.5px] text-foreground outline-none transition-colors",
        "placeholder:text-subtle selection:bg-signal selection:text-signal-foreground",
        "file:inline-flex file:border-0 file:bg-transparent file:text-[12.5px] file:font-medium",
        "hover:bg-panel-2 focus-visible:bg-panel focus-visible:ring-2 focus-visible:ring-ring/35",
        "disabled:pointer-events-none disabled:opacity-50",
        className,
      )}
      {...props}
    />
  );
}

export { Input };
