use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;

use crate::adapters::SourceScan;
use crate::model::{Breakdown, SessionRecord, SourceSummary};

/// DeepSeek 的 dsh agent：`~/.dsh/sessions/<项目 slug>/session-<uuid>/session.v4.jsonl.zstd`。
/// 首行 `type=session` 给 id/创建时间/cwd；`assistant/message` 行带 `usage.totalTokens`。
pub fn scan(root: &Path) -> SourceScan {
    let started = Instant::now();
    let root_str = root.to_string_lossy().to_string();
    if !root.is_dir() {
        return SourceScan::missing("dsh", "DeepSeek dsh", "jsonl", &root_str, "未找到 sessions 目录");
    }

    let files = collect(root);
    let mut summary = SourceSummary::new("dsh", "DeepSeek dsh", "jsonl", &root_str);
    summary.status = if files.is_empty() {
        "empty".to_string()
    } else {
        "ok".to_string()
    };
    if files.is_empty() {
        summary.note = Some("目录存在但没有会话文件".to_string());
    }

    let mut sessions = Vec::with_capacity(files.len());
    let mut failed = 0usize;
    for path in files {
        match parse_session(root, &path) {
            Ok(record) => sessions.push(record),
            Err(_) => failed += 1,
        }
    }
    if failed > 0 {
        summary.note = Some(format!("{failed} 个会话文件无法解析"));
    }
    summary.db_bytes = sessions.iter().map(|s| s.store_bytes).sum();
    summary.elapsed_ms = started.elapsed().as_millis() as u64;
    SourceScan { summary, sessions }.finish()
}

fn collect(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file() && entry.file_name() == "session.v4.jsonl.zstd" {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn parse_session(root: &Path, path: &Path) -> Result<SessionRecord, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let disk_bytes = meta.len();
    let updated = crate::time::file_ms(meta.modified());

    let file = File::open(path).map_err(|e| e.to_string())?;
    let decoder =
        zstd::stream::read::Decoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
    let reader = BufReader::with_capacity(1 << 16, decoder);

    let mut session_id: Option<String> = None;
    let mut directory: Option<String> = None;
    let mut created = 0i64;
    let mut title: Option<String> = None;
    let mut messages = 0u64;
    let mut parts = 0u64;
    let mut tokens: u64 = 0;
    let mut payload_bytes = 0u64;
    let mut models: Vec<String> = Vec::new();
    let mut breakdown = Breakdown::default();

    for line in reader.lines() {
        let Ok(line) = line else { continue };
        if line.trim().is_empty() {
            continue;
        }
        parts += 1;
        payload_bytes += line.len() as u64 + 1;
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            breakdown.other += line.len() as u64;
            continue;
        };
        let kind = value.get("type").and_then(Value::as_str).unwrap_or_default();
        let data = value.get("data");

        if kind == "session" {
            session_id = value
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string);
            directory = value.get("cwd").and_then(Value::as_str).map(str::to_string);
            created = value
                .get("createdAt")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            breakdown.other += line.len() as u64;
            continue;
        }

        if kind == "session/title" {
            if let Some(text) = data
                .and_then(|d| d.get("title"))
                .and_then(Value::as_str)
                .or_else(|| data.and_then(|d| d.get("text")).and_then(Value::as_str))
            {
                title = crate::util::make_title(text);
            }
            breakdown.other += line.len() as u64;
            continue;
        }

        if kind == "user/message" || kind == "assistant/message" || kind == "system/message" {
            messages += 1;
            if kind == "user/message" && title.is_none() {
                if let Some(content) = data.and_then(|d| d.get("content")) {
                    let mut parts = Vec::new();
                    if let Some(array) = content.as_array() {
                        for item in array {
                            if let Some(text) = item.get("text").and_then(Value::as_str) {
                                parts.push(text.to_string());
                            }
                        }
                    }
                    title = crate::util::make_title(&parts.join("\n"));
                }
            }
            if let Some(model) = data
                .and_then(|d| d.get("message"))
                .and_then(|m| m.get("source"))
                .and_then(|s| s.get("model"))
                .and_then(Value::as_str)
            {
                if !models.iter().any(|m| m == model) {
                    models.push(model.to_string());
                }
            }
            if kind == "assistant/message" {
                if let Some(total) = data
                    .and_then(|d| d.get("usage"))
                    .and_then(|u| u.get("totalTokens"))
                    .and_then(Value::as_u64)
                {
                    tokens += total;
                }
                if line.contains("\"type\":\"reasoning\"") {
                    breakdown.reasoning += line.len() as u64;
                } else {
                    breakdown.text += line.len() as u64;
                }
            } else {
                breakdown.text += line.len() as u64;
            }
            continue;
        }

        if kind == "tool/call" || kind == "tool/result" {
            breakdown.tool += line.len() as u64;
            continue;
        }
        breakdown.other += line.len() as u64;
    }

    if parts == 0 {
        return Err("空文件".to_string());
    }

    let id = session_id.unwrap_or_else(|| crate::util::relative_id(root, path));
    let mut record = SessionRecord::new(id, "dsh", &path.to_string_lossy());
    record.directory = directory;
    record.title =
        title.unwrap_or_else(|| crate::util::fallback_title(record.directory.as_deref(), "DeepSeek dsh"));
    record.created_at = if created > 0 { created } else { updated };
    record.updated_at = updated;
    record.messages = messages;
    record.parts = parts;
    record.payload_bytes = payload_bytes;
    record.store_bytes = disk_bytes;
    record.tokens = if tokens > 0 { Some(tokens) } else { None };
    record.models = models;
    record.breakdown = breakdown;
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_matches_nothing_when_no_session() {
        // dsh 的文件名是固定的，收集函数不应把其它 zstd 文件当成会话
        let root = std::env::temp_dir().join(format!("asl-dsh-{}", std::process::id()));
        let other = root.join("other.jsonl.zstd");
        std::fs::create_dir_all(&root).unwrap();
        File::create(&other).unwrap();
        assert!(collect(&root).is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn relative_id_uses_parent_session_dir() {
        let root = Path::new("sessions");
        let p = root.join("--D--proj--").join("session-abc").join("session.v4.jsonl.zstd");
        assert_eq!(
            crate::util::relative_id(root, &p),
            "--D--proj--/session-abc/session.v4.jsonl.zstd"
        );
    }

}
