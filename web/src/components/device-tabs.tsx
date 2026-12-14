import { useCallback, useEffect, useState } from "react";
import { Monitor, Server } from "lucide-react";
import { cn } from "@/lib/utils";
import { formatAgo, formatBytes, formatInt } from "@/lib/format";
import { fetchDeviceDetail } from "@/lib/api";
import { SessionTable } from "@/components/session-table";
import type { DeviceDetail, DeviceInfo, ScanCommand, SessionRecord } from "@/types";

type Props = {
  devices: DeviceInfo[];
  stateSessions: SessionRecord[];
  scanning: boolean;
  selectedKey: string | null;
  onSelect: (session: SessionRecord) => void;
  active: string | null;
  onActiveChange: (device: string | null) => void;
  command: ScanCommand | null;
};

function formatTokens(n: number): string {
  if (n >= 1e8) return `${(n / 1e8).toFixed(1)} 亿`;
  if (n >= 1e4) return `${(n / 1e4).toFixed(1)} 万`;
  return formatInt(n);
}

/** 单台设备的指标卡 */
function DeviceMetrics({ detail }: { detail: DeviceDetail }) {
  const i = detail.info;
  const cells = [
    { label: "会话", value: formatInt(i.sessions) },
    { label: "对话正文", value: formatBytes(i.payload_bytes) },
    { label: "实际落盘", value: formatBytes(i.store_bytes) },
    { label: "工作区占用", value: formatBytes(i.workspace_bytes) },
    { label: "累计 tokens", value: formatTokens(i.tokens) },
  ];
  return (
    <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 xl:grid-cols-5">
      {cells.map((cell) => (
        <div key={cell.label} className="rounded-lg bg-panel px-3.5 py-3 shadow-elev1">
          <div className="text-[11px] tracking-[0.06em] text-subtle">{cell.label}</div>
          <div className="mt-1 font-mono text-[19px] leading-6 font-semibold tabular-nums text-foreground">
            {cell.value}
          </div>
        </div>
      ))}
    </div>
  );
}

export function DeviceTabs({
  devices,
  stateSessions,
  scanning,
  selectedKey,
  onSelect,
  active,
  onActiveChange,
  command,
}: Props) {
  const [details, setDetails] = useState<Record<string, DeviceDetail | null>>({});
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadDetail = useCallback(async (name: string) => {
    setLoading(true);
    setError(null);
    try {
      const detail = await fetchDeviceDetail(name);
      setDetails((prev) => ({ ...prev, [name]: detail }));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "加载设备详情失败");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    // 每次切到某设备都重新拉，保证服务端重启/新上报后数据是最新的
    if (active && !details[active]) void loadDetail(active);
  }, [active, details, loadDetail]);

  const handleTab = (name: string | null) => {
    onActiveChange(name);
  };

  const detail = active ? details[active] : null;
  const sessions = active && detail ? detail.sessions : stateSessions;

  return (
    <section aria-label="设备视图" className="space-y-2.5">
      {devices.length > 0 ? (
      <div className="flex flex-wrap items-center gap-1.5 rounded-lg bg-panel px-2 py-1.5 shadow-elev1">
        <button
          type="button"
          onClick={() => handleTab(null)}
          aria-pressed={active === null}
          className={cn(
            "inline-flex h-8 items-center gap-1.5 rounded-md px-2.5 text-[12px] font-medium transition-colors",
            active === null ? "bg-panel-3 text-foreground shadow-elev1" : "text-muted-foreground hover:bg-panel-2",
          )}
        >
          <Server className="size-3.5" />
          全部设备
        </button>
        <div className="mx-1 h-4 w-px bg-hair" />
        {devices.map((device) => (
          <button
            key={device.name}
            type="button"
            onClick={() => handleTab(device.name)}
            aria-pressed={active === device.name}
            className={cn(
              "inline-flex h-8 items-center gap-1.5 rounded-md px-2.5 font-mono text-[11.5px] transition-colors",
              active === device.name ? "bg-panel-3 text-foreground shadow-elev1" : "text-muted-foreground hover:bg-panel-2",
            )}
            title={`最后上报 ${formatAgo(device.last_report)}`}
          >
            <Monitor className="size-3.5" />
            {device.name}
            <span className="tnum text-subtle">{formatInt(device.sessions)}</span>
            {command && device.name in command.devices ? (
              <span
                className={cn(
                  "size-1.5 rounded-full",
                  command.devices[device.name] >= command.epoch ? "bg-ok" : "bg-signal",
                )}
                title={
                  command.devices[device.name] >= command.epoch
                    ? "已响应本次扫描"
                    : `仍在上报 epoch ${command.devices[device.name]} / ${command.epoch}`
                }
              />
            ) : null}
          </button>
        ))}
        {active ? (
          <span className="ml-auto pr-1 font-mono text-[10px] text-subtle">
            {formatAgo(devices.find((d) => d.name === active)?.last_report ?? 0)}上报
          </span>
        ) : null}
      </div>
      ) : null}

      {active ? (
        loading || !detail ? (
          <div className="rounded-lg bg-panel px-4 py-8 text-center text-[12px] text-subtle shadow-elev1">
            {error ?? "正在加载设备详情…"}
          </div>
        ) : (
          <DeviceMetrics detail={detail} />
        )
      ) : null}

      <SessionTable
        sessions={sessions}
        scanning={scanning}
        selectedKey={selectedKey}
        onSelect={onSelect}
      />
    </section>
  );
}
