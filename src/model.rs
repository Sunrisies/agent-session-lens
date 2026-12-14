use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct State {
    pub version: u64,
    pub scanning: bool,
    pub scanned_at: i64,
    pub duration_ms: u64,
    pub totals: Totals,
    pub sources: Vec<SourceSummary>,
    /// 各设备上报摘要（中心服务端聚合时填充；单机模式为空）
    #[serde(default)]
    pub devices: Vec<DeviceInfo>,
    pub sessions: Vec<SessionRecord>,
    pub warnings: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Totals {
    pub sessions: usize,
    pub payload_bytes: u64,
    pub store_bytes: u64,
    pub workspace_bytes: u64,
    /// 累计 token。Codex 的分段记录的是线程累计值，这里已按线程去重。
    pub tokens: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SourceSummary {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub root: String,
    pub status: String,
    pub sessions: usize,
    pub db_bytes: u64,
    pub payload_bytes: u64,
    pub workspace_bytes: u64,
    pub tokens: u64,
    pub elapsed_ms: u64,
    pub note: Option<String>,
}

impl SourceSummary {
    pub fn new(id: &str, label: &str, kind: &str, root: &str) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
            kind: kind.to_string(),
            root: root.to_string(),
            status: "missing".to_string(),
            sessions: 0,
            db_bytes: 0,
            payload_bytes: 0,
            workspace_bytes: 0,
            tokens: 0,
            elapsed_ms: 0,
            note: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Breakdown {
    pub tool: u64,
    pub text: u64,
    pub reasoning: u64,
    pub file: u64,
    pub other: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SessionRecord {
    pub id: String,
    /// 产生这条会话的设备名（单机模式为本地主机名；服务端聚合后区分设备）
    pub device: String,
    pub source: String,
    pub title: String,
    pub directory: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub messages: u64,
    pub parts: u64,
    pub payload_bytes: u64,
    pub store_bytes: u64,
    pub workspace_bytes: u64,
    pub workspace_state: String,
    /// 工作区体积是什么时候统计的；工作区有 6 小时缓存，界面要能看出新鲜度。
    pub workspace_measured_at: Option<i64>,
    pub models: Vec<String>,
    pub tokens: Option<u64>,
    /// JSONL 源里同一 agent 线程可能是多个文件（Codex 的 rollout 分段），
    /// 靠它才能把「线程累计 token」去重。
    pub thread_id: Option<String>,
    pub archived: bool,
    pub parent_id: Option<String>,
    pub breakdown: Breakdown,
    pub locator: String,
}

impl SessionRecord {
    pub fn new(id: String, source: &str, locator: &str) -> Self {
        Self {
            id,
            device: crate::device::local_name(),
            source: source.to_string(),
            title: String::new(),
            directory: None,
            created_at: 0,
            updated_at: 0,
            messages: 0,
            parts: 0,
            payload_bytes: 0,
            store_bytes: 0,
            workspace_bytes: 0,
            workspace_state: "pending".to_string(),
            workspace_measured_at: None,
            models: Vec::new(),
            tokens: None,
            thread_id: None,
            archived: false,
            parent_id: None,
            breakdown: Breakdown::default(),
            locator: locator.to_string(),
        }
    }
}

#[derive(Serialize)]
pub struct Health {
    pub ok: bool,
    pub version: u64,
    pub scanning: bool,
    /// 当前角色："server" 或 "agent"
    pub role: String,
    /// 本机设备名
    pub device: String,
    /// 扫描中时的粗粒度进度，空闲时为 null
    pub progress: Option<crate::scan::Progress>,
}

#[derive(Serialize)]
pub struct Unchanged {
    pub unchanged: bool,
    pub version: u64,
    pub scanning: bool,
}

/// 服务端下发给 agent 的扫描指令：代次变化即触发一次扫描上报
#[derive(Serialize, Deserialize, Clone)]
pub struct ScanCommand {
    /// 单调递增的代次，agent 记住上次完成的代次
    pub epoch: u64,
    /// 谁触发的（manual / boot），只用于日志
    pub reason: String,
    /// 服务端期望该设备上报的代次
    pub devices: std::collections::BTreeMap<String, u64>,
}

/// agent 上报给服务端的完整快照
#[derive(Serialize, Deserialize, Clone)]
pub struct AgentReport {
    pub device: String,
    pub reported_at: i64,
    /// 本次上报对应的扫描代次，服务端用它判断该设备是否已响应
    pub epoch: u64,
    pub state: State,
}

/// 服务端记录每台设备的上报情况
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DeviceInfo {
    pub name: String,
    pub last_report: i64,
    pub sessions: usize,
    pub payload_bytes: u64,
    pub store_bytes: u64,
    pub workspace_bytes: u64,
    pub tokens: u64,
}

/// 单台设备的完整统计（给设备 tab 用）
#[derive(Serialize, Clone)]
pub struct DeviceDetail {
    pub info: DeviceInfo,
    /// 该设备各数据源的会话数 / 正文 / token
    pub sources: Vec<SourceSummary>,
    /// 该设备最近一次上报的会话列表
    pub sessions: Vec<SessionRecord>,
}

#[derive(Serialize, Debug)]
pub struct AutostartState {
    pub enabled: bool,
    pub task: String,
    /// 各平台的实现方式（Windows 注册表 / Linux XDG / macOS LaunchAgent）
    pub mechanism: String,
    pub detail: Option<String>,
}

