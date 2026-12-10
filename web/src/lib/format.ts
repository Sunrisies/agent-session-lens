const BYTE_UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

export function formatInt(value: number): string {
  if (!Number.isFinite(value)) return "—";
  return Math.round(value).toLocaleString("en-US");
}

/** 拆成数值与单位，便于把单位排成小字号 */
export function formatBytesParts(bytes: number): { value: string; unit: string } {
  const n = Number.isFinite(bytes) ? Math.max(0, bytes) : 0;
  if (n < 1024) return { value: String(Math.round(n)), unit: "B" };
  let scaled = n / 1024;
  let index = 1;
  while (scaled >= 1024 && index < BYTE_UNITS.length - 1) {
    scaled /= 1024;
    index += 1;
  }
  const digits = scaled >= 100 ? 0 : scaled >= 10 ? 1 : 2;
  return { value: scaled.toFixed(digits), unit: BYTE_UNITS[index] };
}

export function formatBytes(bytes: number): string {
  const { value, unit } = formatBytesParts(bytes);
  return `${value} ${unit}`;
}

/**
 * token 用中文习惯的进位单位：亿 / 万。
 * 5,179,475,639 → 51.8 亿；94,180,905 → 9418 万。
 */
export function formatTokensParts(tokens: number): { value: string; unit: string } {
  const n = Number.isFinite(tokens) ? Math.max(0, tokens) : 0;
  if (n < 10_000) return { value: formatInt(n), unit: "" };
  if (n < 100_000_000) {
    const scaled = n / 10_000;
    const digits = scaled >= 1000 ? 0 : scaled >= 100 ? 1 : 2;
    return { value: scaled.toFixed(digits), unit: "万" };
  }
  const scaled = n / 100_000_000;
  const digits = scaled >= 100 ? 0 : scaled >= 10 ? 1 : 2;
  return { value: scaled.toFixed(digits), unit: "亿" };
}

export function formatTokens(tokens: number): string {
  const { value, unit } = formatTokensParts(tokens);
  return unit ? `${value} ${unit}` : value;
}


export function formatPercent(part: number, total: number): string {
  if (!total || total <= 0) return "0%";
  const ratio = (part / total) * 100;
  if (ratio === 0) return "0%";
  if (ratio < 0.1) return "<0.1%";
  return `${ratio >= 10 ? ratio.toFixed(0) : ratio.toFixed(1)}%`;
}

export function percentOf(part: number, total: number): number {
  if (!total || total <= 0) return 0;
  return Math.min(100, Math.max(0, (part / total) * 100));
}

export function formatDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return "—";
  if (ms < 1000) return `${Math.round(ms)}ms`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)}s`;
  const minutes = Math.floor(ms / 60_000);
  const seconds = Math.round((ms % 60_000) / 1000);
  return `${minutes}m${seconds.toString().padStart(2, "0")}s`;
}

function pad(value: number): string {
  return value.toString().padStart(2, "0");
}

/** 2026-03-04 14:22 */
export function formatDateTime(ms: number): string {
  if (!ms) return "—";
  const d = new Date(ms);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** 2026-03-04 14:22:07 */
export function formatTimestamp(ms: number): string {
  if (!ms) return "—";
  const d = new Date(ms);
  return `${formatDateTime(ms)}:${pad(d.getSeconds())}`;
}

/** 14:22:07 */
export function formatClock(ms: number): string {
  if (!ms) return "—";
  const d = new Date(ms);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

export function formatAgo(ms: number, now = Date.now()): string {
  if (!ms) return "—";
  const diff = Math.max(0, now - ms);
  if (diff < 45_000) return "刚刚";
  if (diff < 3_600_000) return `${Math.round(diff / 60_000)} 分钟前`;
  if (diff < 86_400_000) return `${Math.round(diff / 3_600_000)} 小时前`;
  if (diff < 30 * 86_400_000) return `${Math.round(diff / 86_400_000)} 天前`;
  return formatDateTime(ms);
}


