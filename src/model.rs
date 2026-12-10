use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct State {
    pub version: u64,
    pub scanning: bool,
    pub scanned_at: i64,
    pub duration_ms: u64,
    pub totals: Totals,
    pub sources: Vec<SourceSummary>,
    pub sessions: Vec<SessionRecord>,
    pub warnings: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Totals {
    pub sessions: usize,
    pub payload_bytes: u64,
    pub store_bytes: u64,
    pub workspace_bytes: u64,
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
    pub models: Vec<String>,
    pub tokens: Option<u64>,
    pub archived: bool,
    pub parent_id: Option<String>,
    pub breakdown: Breakdown,
    pub locator: String,
}

impl SessionRecord {
    pub fn new(id: String, source: &str, locator: &str) -> Self {
        Self {
            id,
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
            models: Vec::new(),
            tokens: None,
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
}

#[derive(Serialize)]
pub struct Unchanged {
    pub unchanged: bool,
    pub version: u64,
    pub scanning: bool,
}

#[derive(Serialize, Debug)]
pub struct AutostartState {
    pub enabled: bool,
    pub task: String,
    pub detail: Option<String>,
}

