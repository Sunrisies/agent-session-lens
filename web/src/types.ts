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
  elapsed_ms: number;
  note: string | null;
};

export type SessionRecord = {
  id: string;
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
  sessions: SessionRecord[];
  warnings: string[];
};

export type UnchangedState = {
  unchanged: true;
  version: number;
  scanning: boolean;
};

export type StateResponse = LensState | UnchangedState;

export type AutostartState = {
  enabled: boolean;
  task: string;
  detail: string | null;
};
