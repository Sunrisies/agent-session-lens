use crate::model::{SessionRecord, SourceSummary};

pub mod claude;
pub mod cline;
pub mod dsh;
pub mod codex;
pub mod gemini;
pub mod opencode;
pub mod pi;
pub mod qoder;

pub struct SourceScan {
    pub summary: SourceSummary,
    pub sessions: Vec<SessionRecord>,
}

impl SourceScan {
    pub fn missing(id: &str, label: &str, kind: &str, root: &str, note: &str) -> Self {
        let mut summary = SourceSummary::new(id, label, kind, root);
        summary.note = Some(note.to_string());
        Self {
            summary,
            sessions: Vec::new(),
        }
    }

    pub fn finish(mut self) -> Self {
        self.summary.sessions = self.sessions.len();
        self.summary.payload_bytes = self.sessions.iter().map(|s| s.payload_bytes).sum();
        self.summary.tokens = self.sessions.iter().filter_map(|s| s.tokens).sum();
        if self.summary.status == "missing" && !self.sessions.is_empty() {
            self.summary.status = "ok".to_string();
        }
        self
    }
}
