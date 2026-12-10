use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;

use crate::adapters::SourceScan;
use crate::model::{Breakdown, SessionRecord, SourceSummary};
use crate::time::{file_ms, iso_to_ms};

/// Gemini CLI 的会话是 `~/.gemini/tmp/<项目名>/chats/session-*.jsonl`：
/// 首行是元数据，之后每行是 `{"$set":{...}}` 形式的增量补丁。
pub fn scan(root: &Path) -> SourceScan {
    let started = Instant::now();
    let root_str = root.to_string_lossy().to_string();
    if !root.is_dir() {
        return SourceScan::missing("gemini", "Gemini CLI", "jsonl", &root_str, "未找到 tmp 目录");
    }

    let files = collect(root);
    let mut summary = SourceSummary::new("gemini", "Gemini CLI", "jsonl", &root_str);
    summary.status = if files.is_empty() {
        "empty".to_string()
    } else {
        "ok".to_string()
    };

    let mut sessions = Vec::with_capacity(files.len());
    let mut failed = 0usize;
    for (path, workspace) in files {
        match parse_session(root, &path, workspace.as_deref()) {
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

fn collect(root: &Path) -> Vec<(PathBuf, Option<String>)> {
    let mut out = Vec::new();
    let Ok(projects) = std::fs::read_dir(root) else {
        return out;
    };
    for project in projects.flatten() {
        let project_dir = project.path();
        if !project_dir.is_dir() {
            continue;
        }
        let workspace = std::fs::read_to_string(project_dir.join(".project_root"))
            .ok()
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty());
        let chats = project_dir.join("chats");
        let Ok(entries) = std::fs::read_dir(&chats) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("session-") && name.ends_with(".jsonl") {
                out.push((path, workspace.clone()));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn parse_session(root: &Path, path: &Path, workspace: Option<&str>) -> Result<SessionRecord, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let file_bytes = meta.len();
    let file_mtime = file_ms(meta.modified());

    let file = File::open(path).map_err(|e| e.to_string())?;
    let reader = BufReader::with_capacity(1 << 16, file);

    let mut created = 0i64;
    let mut updated = 0i64;
    let mut title: Option<String> = None;
    let mut messages = 0u64;
    let mut lines = 0u64;
    let mut breakdown = Breakdown::default();

    for line in reader.lines() {
        let Ok(line) = line else { continue };
        if line.trim().is_empty() {
            continue;
        }
        lines += 1;
        let len = line.len() as u64;
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            breakdown.other += len;
            continue;
        };

        if lines == 1 {
            created = value
                .get("startTime")
                .and_then(Value::as_str)
                .and_then(iso_to_ms)
                .unwrap_or(0);
            updated = value
                .get("lastUpdated")
                .and_then(Value::as_str)
                .and_then(iso_to_ms)
                .unwrap_or(created);
            continue;
        }

        let Some(patch) = value.get("$set") else {
            breakdown.other += len;
            continue;
        };

        if let Some(stamp) = patch.get("lastUpdated").and_then(Value::as_str) {
            if let Some(ms) = iso_to_ms(stamp) {
                updated = updated.max(ms);
            }
        }

        let Some(items) = patch.get("messages").and_then(Value::as_array) else {
            continue;
        };
        messages = messages.max(items.len() as u64);

        // 一行是一个 $set 补丁，整行的字节只能计一次；按这一行里包含的内容类型
        // 归类，否则分解量会随消息条数成倍放大，超过对话正文总量。
        let mut has_tool = false;
        let mut has_dialog = false;
        for item in items {
            let kind = item.get("type").and_then(Value::as_str).unwrap_or_default();
            if is_tool_call(item) {
                has_tool = true;
            } else if kind == "user" || kind == "gemini" {
                has_dialog = true;
            }
            if title.is_none() && kind == "user" {
                title = extract_text(item);
            }
        }
        if has_tool {
            breakdown.tool += len;
        } else if has_dialog {
            breakdown.text += len;
        } else {
            breakdown.other += len;
        }
    }

    if lines == 0 {
        return Err("空文件".to_string());
    }


    let mut record = SessionRecord::new(crate::util::relative_id(root, path), "gemini", &path.to_string_lossy());
    record.directory = workspace.map(str::to_string);
    record.title = title.unwrap_or_else(|| crate::util::fallback_title(record.directory.as_deref(), "Gemini CLI"));
    record.created_at = if created > 0 { created } else { file_mtime };
    record.updated_at = if updated > 0 { updated } else { file_mtime };
    record.messages = messages;
    record.parts = lines;
    record.payload_bytes = file_bytes;
    record.store_bytes = file_bytes;
    record.breakdown = breakdown;
    Ok(record)
}

fn extract_text(item: &Value) -> Option<String> {
    let content = item.get("content")?;
    let mut parts = Vec::new();
    if let Some(array) = content.as_array() {
        for part in array {
            if let Some(text) = part.get("text").and_then(Value::as_str) {
                parts.push(text.to_string());
            }
        }
    } else if let Some(text) = content.as_str() {
        parts.push(text.to_string());
    }
    crate::util::make_title(&parts.join("\n"))
}

fn is_tool_call(item: &Value) -> bool {
    item.get("content")
        .and_then(Value::as_array)
        .map(|parts| {
            parts.iter().any(|p| {
                p.get("functionCall").is_some() || p.get("functionResponse").is_some()
            })
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// 一行 $set 里可能有几十条消息，整行字节只该计一次；
    /// 早期实现按消息条数累加整行长度，分解总量会超过对话正文。
    #[test]
    fn breakdown_counts_each_line_once() {
        let meta = r#"{"sessionId":"a2a-server","startTime":"2026-12-01T00:00:00.000Z","lastUpdated":"2026-12-01T00:00:10.000Z"}"#;
        let patch = r#"{"$set":{"messages":[{"type":"user","content":[{"text":"帮我看看这个报错"}]},{"type":"gemini","content":[{"text":"好的，我先读一下日志"}]},{"type":"gemini","content":[{"text":"已经定位到问题"}]}],"lastUpdated":"2026-12-01T00:00:10.000Z"}}"#;

        let dir = std::env::temp_dir().join(format!("asl-gemini-{}", std::process::id()));
        let chats = dir.join("proj").join("chats");
        std::fs::create_dir_all(&chats).unwrap();
        let path = chats.join("session-2026-12-01T00-00-a2a-server.jsonl");
        let mut file = File::create(&path).unwrap();
        writeln!(file, "{meta}").unwrap();
        writeln!(file, "{patch}").unwrap();
        drop(file);

        let record = parse_session(&dir, &path, Some("D:\\proj")).unwrap();
        let parts = record.breakdown.tool
            + record.breakdown.text
            + record.breakdown.reasoning
            + record.breakdown.file
            + record.breakdown.other;

        assert_eq!(record.messages, 3);
        assert_eq!(record.title, "帮我看看这个报错");
        assert_eq!(parts, patch.len() as u64, "分解总量应等于补丁行字节");
        assert!(parts < record.payload_bytes, "分解不应超过整文件字节");

        std::fs::remove_dir_all(&dir).ok();
    }
}
