export type SourceStatus = "ok" | "missing" | "error" | "empty";

export type WorkspaceState = "measured" | "shared" | "denied" | "pending";

export type Breakdown = {
  tool: number;
  text: number;
  reasoning: number;
  file: number;
  other: number;
};

export type Totals = {
  sessions: number;
  payload_bytes: number;
  store_bytes: number;
  workspace_bytes: number;
  /** 全部来源的 token 合计；token 已按 thread_id 去重 */
  tokens: number;
};

export type SourceSummary = {
  id: string;
  label: string;
  kind: string;
  root: string;
  status: SourceStatus | string;
  sessions: number;
  db_bytes: number;
  payload_bytes: number;
  workspace_bytes: number;
  /** 该来源记录到的 token；未记录 token 的来源为 0 */
  tokens: number;
  elapsed_ms: number;
  note: string | null;
};

export type DeviceInfo = {
  name: string;
  last_report: number;
  sessions: number;
  payload_bytes: number;
  store_bytes: number;
  workspace_bytes: number;
  tokens: number;
};

export type DeviceDetail = {
  info: DeviceInfo;
  sources: SourceSummary[];
  sessions: SessionRecord[];
};

export type SessionRecord = {
  id: string;
  /** 产生该会话的设备；单机模式下为本机名 */
  device: string;
  source: string;
  title: string;
  directory: string | null;
  created_at: number;
  updated_at: number;
  messages: number;
  parts: number;
  payload_bytes: number;
  store_bytes: number;
  workspace_bytes: number;
  workspace_state: WorkspaceState | string;
  /** 工作区体积的统计时刻（epoch ms），工作区有缓存，界面用它说明新鲜度 */
  workspace_measured_at: number | null;
  models: string[];
  tokens: number | null;
  /**
   * Codex 的线程 ID。同一线程可能有多个 rollout 文件，
   * 每个文件都记着线程结束时的累计 token，所以汇总时必须按它去重。
   */
  thread_id: string | null;
  archived: boolean;
  parent_id: string | null;
  breakdown: Breakdown;
  locator: string;
};

export type LensState = {
  version: number;
  scanning: boolean;
  scanned_at: number;
  duration_ms: number;
  totals: Totals;
  sources: SourceSummary[];
  devices: DeviceInfo[];
  sessions: SessionRecord[];
  warnings: string[];
};

export type UnchangedState = {
  unchanged: true;
  version: number;
  scanning: boolean;
};

export type StateResponse = LensState | UnchangedState;

/** 粗粒度扫描进度：百分比 + 当前阶段名，不追求精确 */
export type ScanCommand = {
  epoch: number;
  reason: string;
  devices: Record<string, number>;
};

export type ScanProgress = {
  percent: number;
  stage: string;
};

export type AutostartState = {
  enabled: boolean;
  task: string;
  /** 当前平台的实现方式（Windows 注册表 / Linux XDG / macOS LaunchAgent） */
  mechanism: string;
  detail: string | null;
};
