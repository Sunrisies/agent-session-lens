export type SourceMeta = {
  id: string;
  label: string;
  kind: "sqlite" | "jsonl";
};

/** 顺序即界面上的固定顺序，避免按数据出现次序抖动 */
export const SOURCES: SourceMeta[] = [
  { id: "mimocode", label: "mimocode", kind: "sqlite" },
  { id: "opencode", label: "opencode", kind: "sqlite" },
  { id: "kilo", label: "kilo", kind: "sqlite" },
  { id: "codex", label: "Codex", kind: "jsonl" },
  { id: "gemini", label: "Gemini CLI", kind: "jsonl" },
  { id: "dsh", label: "DeepSeek dsh", kind: "jsonl" },
  { id: "pi", label: "Pi", kind: "jsonl" },
  { id: "qoder", label: "Qoder", kind: "jsonl" },
  { id: "cline", label: "Cline", kind: "jsonl" },
  { id: "claude", label: "Claude Code", kind: "jsonl" },
];

export const SOURCE_IDS = SOURCES.map((s) => s.id);

const META_BY_ID = new Map(SOURCES.map((s) => [s.id, s]));

export function sourceMeta(id: string): SourceMeta {
  return (
    META_BY_ID.get(id) ?? {
      id,
      label: id,
      kind: id === "mimocode" || id === "opencode" || id === "kilo" ? "sqlite" : "jsonl",
    }
  );
}

export function sourceLabel(id: string): string {
  return sourceMeta(id).label;
}

/** 来源配色走 CSS 变量，深色/浅色各有一套取值 */
export function sourceColor(id: string): string {
  return `var(--src-${id}, var(--subtle))`;
}

export function sourceSoftColor(id: string): string {
  return `var(--src-${id}-soft, color-mix(in oklab, var(--subtle) 14%, transparent))`;
}

export function isSqliteSource(id: string): boolean {
  return sourceMeta(id).kind === "sqlite";
}
