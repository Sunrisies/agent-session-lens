/**
 * DEV ONLY —— 真实后端未启动时的兜底数据。
 *
 * 调用点全部在 `import.meta.env.DEV` 分支里（见 lib/api.ts），生产构建时该分支被
 * 静态替换为 false，模块不会被包含进 dist。数据仅为验证布局用，不含任何真实会话内容。
 */
import type {
  AutostartState,
  Breakdown,
  SessionRecord,
  SourceSummary,
  StateResponse,
  LensState,
} from "@/types";

export type DevMock = {
  state: (since?: number) => Promise<StateResponse>;
  rescan: () => Promise<{ ok: boolean }>;
  autostart: () => Promise<AutostartState>;
  setAutostart: (enabled: boolean) => Promise<AutostartState>;
};

function mulberry32(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const rand = mulberry32(20260304);
const pick = <T,>(items: readonly T[]): T => items[Math.floor(rand() * items.length)];
const between = (min: number, max: number) => min + rand() * (max - min);
const intBetween = (min: number, max: number) => Math.floor(between(min, max + 1));

const TITLES = [
  "这个项目目前存在什么问题？",
  "重构 auth 中间件，去掉重复的 token 校验",
  "帮我读一下 build.rs 里的资源内嵌逻辑",
  "为什么 cargo build 在 Windows 上链接失败",
  "把这份 spec 拆成可执行的 task 列表",
  "Postgres 迁移脚本 review",
  "实现一个只读的 SQLite 适配器",
  "排查 TUI 渲染闪烁",
  "为 session 表补上 FTS 索引",
  "写一份面向新人的仓库导览",
  "zstd 帧解压后元数据丢失",
  "优化 2700 行表格的首屏渲染",
  "把 tailwind v3 配置迁移到 v4",
  "Add pagination to the session table",
  "Investigate 64MB rollout file",
  "Fix workspace byte dedup by normalized path",
  "Make the HTTP server use a fixed thread pool",
  "Cross-check opencode payload vs db size",
  "给详情面板加上 part 类型分解",
  "滚动条在深色主题下太亮",
  "梳理 6 个数据源的字段映射",
  "为什么 part 表占了 194MB",
  "写单元测试覆盖 gemini 的 $set 增量格式",
  "把计划任务改成 ONLOGON + 延迟 15 秒",
  "Reduce cold start by caching payload aggregates",
  "检查所有接口是否都设了 no-store",
  "用户反馈找不到自己的工作区",
  "把体积指标拆成正文/落盘/工作区三层",
];

const DIRECTORIES = [
  "C:\\Users\\hover\\XiaomiMiMoProjects\\.mimo-sessions\\2026\\12\\10\\ai-agent",
  "D:\\orca\\daili\\sensenova-proxy",
  "C:\\Users\\hover\\projects\\agent-session-lens",
  "D:\\work\\pixel-engine",
  "C:\\Users\\hover\\Documents\\writing\\novel-atlas",
  "E:\\code\\mimo-desktop",
  "C:\\Users\\hover\\projects\\lens-web",
  "D:\\orca\\worktrees\\feature-fts-index",
  "C:\\Users\\hover\\AppData\\Roaming\\Xiaomi MiMo\\engine-config",
  "D:\\research\\kv-cache-offload",
  "C:\\Users\\hover\\.claude\\projects\\C--Users-hover-projects-lens",
  "E:\\games\\threejs-prototype",
  "C:\\Users\\hover\\projects\\internal-tools",
  "D:\\orca\\daili\\gateway-router",
];

type Profile = {
  id: string;
  label: string;
  count: number;
  medianPayload: number;
  spread: number;
  toolShare: number;
  fileShare: number;
  models: string[];
};

const PROFILES: Profile[] = [
  {
    id: "mimocode",
    label: "mimocode",
    count: 163,
    medianPayload: 420_000,
    spread: 2.3,
    toolShare: 0.72,
    fileShare: 0.06,
    models: ["claude-opus-4-8", "mimo-v2.5-pro"],
  },
  {
    id: "opencode",
    label: "opencode",
    count: 534,
    medianPayload: 240_000,
    spread: 2.6,
    toolShare: 0.68,
    fileShare: 0.05,
    models: ["claude-sonnet-4-6", "claude-opus-4-8"],
  },
  {
    id: "kilo",
    label: "kilo",
    count: 0,
    medianPayload: 180_000,
    spread: 2,
    toolShare: 0.6,
    fileShare: 0.04,
    models: ["kilo-pro-1"],
  },
  {
    id: "codex",
    label: "codex",
    count: 147,
    medianPayload: 960_000,
    spread: 2.9,
    toolShare: 0.55,
    fileShare: 0.12,
    models: ["gpt-5.1-codex"],
  },
  {
    id: "gemini",
    label: "gemini",
    count: 180,
    medianPayload: 62_000,
    spread: 1.9,
    toolShare: 0.42,
    fileShare: 0.03,
    models: ["gemini-3-pro"],
  },
  {
    id: "claude",
    label: "claude",
    count: 0,
    medianPayload: 300_000,
    spread: 2,
    toolShare: 0.6,
    fileShare: 0.05,
    models: ["claude-sonnet-4-6"],
  },
];

function buildBreakdown(payload: number, profile: Profile): Breakdown {
  const tool = Math.round(payload * profile.toolShare * between(0.85, 1.05));
  const file = Math.round(payload * profile.fileShare * between(0.5, 1.4));
  const reasoning = Math.round(payload * between(0.04, 0.12));
  const remainder = Math.max(0, payload - tool - file - reasoning);
  const text = Math.round(remainder * between(0.6, 0.85));
  const other = Math.max(0, remainder - text);
  return { tool, text, reasoning, file, other };
}

function buildSessions(): SessionRecord[] {
  const sessions: SessionRecord[] = [];
  const now = Date.now();
  const dbBytes: Record<string, number> = {
    mimocode: 194_000_000,
    opencode: 1_281_600_000,
    kilo: 0,
  };
  const payloadBySource: Record<string, number> = {};

  for (const profile of PROFILES) {
    for (let i = 0; i < profile.count; i += 1) {
      const created = now - intBetween(2, 420) * 86_400_000 - intBetween(0, 86_400_000);
      const updated = Math.min(now, created + intBetween(1, 14) * 3_600_000);
      // 对数正态：大多数几万到几十万字节，少数几十 MB
      const magnitude = Math.exp(rand() * profile.spread) / Math.exp(profile.spread / 2);
      let payload = Math.round(profile.medianPayload * magnitude);
      if (rand() < 0.012) payload = intBetween(9_000_000, 29_000_000);
      else if (rand() < 0.06) payload = intBetween(3_000_000, 9_000_000);
      payload = Math.max(1_200, payload);

      const isSqlite = profile.id === "mimocode" || profile.id === "opencode" || profile.id === "kilo";
      const messages = Math.max(1, Math.round(payload / intBetween(6_000, 22_000)));
      const parts = messages * intBetween(3, 9);

      const roll = rand();
      let workspaceBytes = 0;
      let workspaceState = "measured";
      if (profile.id === "gemini" && roll < 0.35) {
        workspaceState = "shared";
      } else if (roll < 0.04) {
        workspaceState = "denied";
      } else if (roll < 0.1) {
        workspaceState = "pending";
      } else if (roll < 0.32) {
        workspaceState = "shared";
      } else if (roll < 0.36) {
        workspaceState = "denied";
      } else {
        workspaceBytes = Math.round(between(40_000, 48_000_000));
      }

      const modelCount = rand() < 0.22 ? 2 : 1;
      const models: string[] = [];
      for (let m = 0; m < modelCount; m += 1) {
        const model = pick(profile.models);
        if (!models.includes(model)) models.push(model);
      }

      sessions.push({
        id: `ses_${profile.id.slice(0, 2)}${Math.floor(rand() * 0xffffffffffff).toString(16)}`,
        device: "local",
        source: profile.id,
        title: rand() < 0.04 ? "" : pick(TITLES),
        directory: rand() < 0.07 ? null : pick(DIRECTORIES),
        created_at: created,
        updated_at: updated,
        messages,
        parts,
        payload_bytes: payload,
        store_bytes: isSqlite ? payload : Math.round(payload * between(1.01, 1.08)),
        workspace_bytes: workspaceBytes,
        workspace_state: workspaceState,
        workspace_measured_at: workspaceState === "measured" ? now - Math.round(rand() * 5_000_000) : null,
        models,
        tokens: isSqlite
          ? Math.round(payload / between(3.2, 4.6))
          : profile.id === "codex"
            ? Math.round(payload / between(1.9, 2.6))
            : null,
        thread_id:
          profile.id === "codex"
            ? `01a2${Math.floor(rand() * 0xffffffff).toString(16).padStart(8, "0")}`
            : null,
        archived: rand() < 0.055,
        parent_id: rand() < 0.08 ? `ses_parent_${Math.floor(rand() * 1000)}` : null,
        breakdown: buildBreakdown(payload, profile),
        locator: isSqlite
          ? `C:\\Users\\hover\\.local\\share\\${profile.id}\\${profile.id}.db`
          : `C:\\Users\\hover\\.${profile.id}\\${pick(DIRECTORIES).replace(/[:\\]/g, "-").slice(0, 24)}\\session-${i}.jsonl`,
      });

      payloadBySource[profile.id] = (payloadBySource[profile.id] ?? 0) + payload;
    }
  }

  // SQLite 源的落盘按整库体积 × 该会话正文占比分摊
  for (const session of sessions) {
    const db = dbBytes[session.source];
    if (db && payloadBySource[session.source]) {
      session.store_bytes = Math.round((db * session.payload_bytes) / payloadBySource[session.source]);
    }
  }

  // 单个最大的 rollout 文件撑到 64MB，贴近真实数据
  const biggest = sessions
    .filter((s) => s.source === "codex")
    .sort((a, b) => b.store_bytes - a.store_bytes)[0];
  if (biggest) biggest.store_bytes = 64 * 1024 * 1024;

  return sessions.sort((a, b) => b.payload_bytes - a.payload_bytes);
}

const SESSIONS = buildSessions();

const SOURCE_SUMMARIES: SourceSummary[] = [
  {
    id: "mimocode",
    label: "mimocode",
    kind: "sqlite",
    root: "C:\\Users\\hover\\.local\\share\\mimocode\\mimocode.db",
    status: "ok",
    sessions: 163,
    db_bytes: 194_000_000,
    payload_bytes: 0,
    workspace_bytes: 0,
    tokens: 0,
    elapsed_ms: 320,
    note: null,
  },
  {
    id: "opencode",
    label: "opencode",
    kind: "sqlite",
    root: "C:\\Users\\hover\\.local\\share\\opencode\\opencode.db",
    status: "ok",
    sessions: 534,
    db_bytes: 1_281_600_000,
    payload_bytes: 0,
    workspace_bytes: 0,
    tokens: 0,
    elapsed_ms: 640,
    note: null,
  },
  {
    id: "kilo",
    label: "kilo",
    kind: "sqlite",
    root: "C:\\Users\\hover\\.local\\share\\kilo\\kilo.db",
    status: "missing",
    sessions: 0,
    db_bytes: 0,
    payload_bytes: 0,
    workspace_bytes: 0,
    tokens: 0,
    elapsed_ms: 2,
    note: "文件不存在",
  },
  {
    id: "codex",
    label: "codex",
    kind: "jsonl",
    root: "C:\\Users\\hover\\.codex\\sessions",
    status: "ok",
    sessions: 147,
    db_bytes: 0,
    payload_bytes: 0,
    workspace_bytes: 0,
    tokens: 0,
    elapsed_ms: 1180,
    note: null,
  },
  {
    id: "gemini",
    label: "gemini",
    kind: "jsonl",
    root: "C:\\Users\\hover\\.gemini\\tmp",
    status: "ok",
    sessions: 180,
    db_bytes: 0,
    payload_bytes: 0,
    workspace_bytes: 0,
    tokens: 0,
    elapsed_ms: 410,
    note: null,
  },
  {
    id: "claude",
    label: "claude",
    kind: "jsonl",
    root: "C:\\Users\\hover\\.claude\\projects",
    status: "empty",
    sessions: 0,
    db_bytes: 0,
    payload_bytes: 0,
    workspace_bytes: 0,
    tokens: 0,
    elapsed_ms: 4,
    note: "目录存在但没有会话文件",
  },
];

function totals(sessions: SessionRecord[]): LensState["totals"] {
  const total = { sessions: sessions.length, payload_bytes: 0, store_bytes: 0, workspace_bytes: 0, tokens: 0 };
  for (const s of sessions) {
    total.payload_bytes += s.payload_bytes;
    total.store_bytes += s.store_bytes;
    if (s.workspace_state === "measured") total.workspace_bytes += s.workspace_bytes;
    total.tokens += s.tokens ?? 0;
  }
  return total;
}

let version = 1723;
let scanning = false;
let scannedAt = Date.now() - 46_000;
let rescanTimer: ReturnType<typeof setTimeout> | null = null;

function snapshot(): LensState {
  const sum = totals(SESSIONS);
  const sources = SOURCE_SUMMARIES.map((source) => {
    const own = SESSIONS.filter((s) => s.source === source.id);
    return {
      ...source,
      sessions: own.length,
      payload_bytes: own.reduce((acc, s) => acc + s.payload_bytes, 0),
      workspace_bytes: own.reduce(
        (acc, s) => acc + (s.workspace_state === "measured" ? s.workspace_bytes : 0),
        0,
      ),
      tokens: own.reduce((acc, s) => acc + (s.tokens ?? 0), 0),
    };
  });

  return {
    version,
    scanning,
    scanned_at: scannedAt,
    duration_ms: 4210,
    totals: sum,
    sources,
    devices: [],
    sessions: SESSIONS,
    warnings: [
      "opencode: 3 个会话的 part.data 不是合法 JSON，已跳过该 part",
      "codex: 1 个 rollout 的 zstd 帧不完整，会话元数据缺失",
    ],
  };
}

export const devMock: DevMock = {
  async state(since?: number): Promise<StateResponse> {
    await new Promise((resolve) => setTimeout(resolve, 90));
    if (since !== undefined && since === version) {
      return { unchanged: true, version, scanning };
    }
    return snapshot();
  },

  async rescan() {
    scanning = true;
    if (rescanTimer) clearTimeout(rescanTimer);
    rescanTimer = setTimeout(() => {
      scanning = false;
      version += 1;
      scannedAt = Date.now();
    }, 2400);
    return { ok: true };
  },

  async autostart() {
    await new Promise((resolve) => setTimeout(resolve, 60));
    return { enabled: false, task: "AgentSessionLens", mechanism: "HKCU 注册表 Run 键，登录时启动", detail: null };
  },

  async setAutostart(enabled: boolean) {
    await new Promise((resolve) => setTimeout(resolve, 260));
    return { enabled, task: "AgentSessionLens", mechanism: "HKCU 注册表 Run 键，登录时启动", detail: null };
  },
};
