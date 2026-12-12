use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::{SessionRecord, SourceSummary};
use crate::paths;

/// 适配器输出结构或取数逻辑变更时递增，旧缓存自动作废，避免读到过时字段。
const CACHE_VERSION: u32 = 10;

#[derive(Serialize, Deserialize, Default)]
pub struct Cache {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub sources: HashMap<String, CachedSource>,
    #[serde(default)]
    pub workspaces: HashMap<String, CachedWorkspace>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CachedSource {
    pub fingerprint: String,
    pub summary: SourceSummary,
    pub sessions: Vec<SessionRecord>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CachedWorkspace {
    pub bytes: u64,
    pub measured_at: i64,
    pub state: String,
}

impl Cache {
    pub fn load() -> Self {
        let path = paths::cache_file();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&text) {
            Ok(cache) if cache.version == CACHE_VERSION => cache,
            _ => Self::default(),
        }
    }

    pub fn save(&self) {
        let path = paths::cache_file();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let snapshot = Cache {
            version: CACHE_VERSION,
            sources: self.sources.clone(),
            workspaces: self.workspaces.clone(),
        };
        if let Ok(text) = serde_json::to_string(&snapshot) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}
