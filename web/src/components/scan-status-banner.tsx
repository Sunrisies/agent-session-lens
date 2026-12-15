import { AlertCircle, CheckCircle2, LoaderCircle, RefreshCw } from "lucide-react";
import { cn } from "@/lib/utils";
import type { ScanRequest } from "@/hooks/use-lens-state";
import type { DeviceInfo, ScanCommand } from "@/types";

type Props = {
  request: ScanRequest;
  command: ScanCommand | null;
  devices: DeviceInfo[];
  onRetry: () => void;
  onDismiss: () => void;
};

export function ScanStatusBanner({ request, command, devices, onRetry, onDismiss }: Props) {
  if (request.status === "idle") return null;

  const pending = request.status === "pending";
  const failed = request.status === "failed";
  const done = request.status === "done";
  const target = request.targetEpoch ?? command?.epoch ?? 0;
  const current = command?.epoch ?? 0;
  const registered = Object.keys(command?.devices ?? {});
  const acked = registered.filter((name) => (command?.devices[name] ?? 0) >= current).length;

  const tone = failed
    ? "shadow-[inset_0_0_0_1px_var(--bad)] text-[var(--bad)]"
    : done
      ? "bg-ok/10 text-ok shadow-[inset_0_0_0_1px_var(--ok)]"
      : "bg-signal/10 text-signal shadow-[inset_0_0_0_1px_var(--signal)]";

  const label = failed
    ? `扫描指令下发失败：${request.error ?? "未知错误"}`
    : done
      ? `扫描完成 · ${acked}/${registered.length || devices.length} 台设备已上报`
      : current > target
        ? `正在等待设备上报 · ${acked}/${registered.length || devices.length} 台已响应（指令 #${target} → 当前 #${current}）`
        : `扫描指令已下发（#${target || "…"}），等待设备接收…`;

  return (
    <div
      role="status"
      aria-live="polite"
      className={cn(
        "flex flex-wrap items-center gap-2 rounded-lg px-3.5 py-2.5 text-[12.5px] font-medium shadow-elev1",
        tone,
      )}
    >
      {failed ? (
        <AlertCircle className="size-4 shrink-0" />
      ) : done ? (
        <CheckCircle2 className="size-4 shrink-0" />
      ) : (
        <LoaderCircle className="size-4 shrink-0 animate-spin" />
      )}
      <span className="min-w-0 flex-1">{label}</span>

      {pending && registered.length > 0 ? (
        <div className="flex flex-wrap items-center gap-1.5">
          {devices.map((device) => {
            const ok = (command?.devices[device.name] ?? 0) >= current && current > 0;
            return (
              <span
                key={device.name}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-md bg-panel/80 px-2 py-1 font-mono text-[11px]",
                  ok ? "text-ok" : "text-muted-foreground",
                )}
              >
                {ok ? <CheckCircle2 className="size-3" /> : <LoaderCircle className="size-3 animate-spin" />}
                {device.name}
              </span>
            );
          })}
        </div>
      ) : null}

      {failed ? (
        <button
          type="button"
          onClick={onRetry}
          className="inline-flex items-center gap-1.5 rounded-md bg-panel/80 px-2.5 py-1 text-[11.5px] hover:bg-panel-2"
        >
          <RefreshCw className="size-3" />
          重试
        </button>
      ) : null}

      {done ? (
        <button
          type="button"
          onClick={onDismiss}
          className="rounded-md bg-panel/80 px-2.5 py-1 text-[11.5px] hover:bg-panel-2"
        >
          知道了
        </button>
      ) : null}
    </div>
  );
}
