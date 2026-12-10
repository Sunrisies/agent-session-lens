use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;

use crate::adapters::SourceScan;
use crate::model::{Breakdown, SessionRecord, SourceSummary};
use crate::time::{file_ms, iso_to_ms};

/// Qoder 把会话写成 `~/.qoder/projects/<slug>/<uuid>.jsonl`，格式接近 Claude Code：
/// `workspace-directories` 给工作区，`user`/`assistant` 行给消息。
/// 它的 `usage` 字段在本机实测恒为 0，所以不提供 token 统计。
pub fn scan(root: &Path) -> SourceScan {
    let started = Instant::now();
    let root_str = root.to_string_lossy().to_string();
    if !root.is_dir() {
        return SourceScan::missing("qoder", "Qoder", "jsonl", &root_str, "未找到 projects 目录");
    }

    let files = collect(root);
    let mut summary = SourceSummary::new("qoder", "Qoder", "jsonl", &root_str);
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
            } else if file_type.is_file()
                && path
                    .extension()
                    .map(|ext| ext.eq_ignore_ascii_case("jsonl"))
                    .unwrap_or(false)
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn parse_session(root: &Path, path: &Path) -> Result<SessionRecord, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let file_bytes = meta.len();
    let file_mtime = file_ms(meta.modified());

    let file = File::open(path).map_err(|e| e.to_string())?;
    let reader = BufReader::with_capacity(1 << 16, file);

    let mut directory: Option<String> = None;
    let mut created = 0i64;
    let mut updated = 0i64;
    let mut title: Option<String> = None;
    let mut messages = 0u64;
    let mut parts = 0u64;
    let mut model: Option<String> = None;
    let mut breakdown = Breakdown::default();

    for line in reader.lines() {
        let Ok(line) = line else { continue };
        if line.trim().is_empty() {
            continue;
        }
        parts += 1;
        let len = line.len() as u64;

        if let Some(stamp) = extract_timestamp(&line) {
            if let Some(ms) = iso_to_ms(&stamp) {
                if created == 0 {
                    created = ms;
                }
                updated = updated.max(ms);
            }
        }

        if directory.is_none() && line.contains("\"workspace-directories\"") {
            if let Ok(value) = serde_json::from_str::<Value>(&line) {
                directory = value
                    .get("directories")
                    .and_then(Value::as_array)
                    .and_then(|list| list.first())
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
            breakdown.other += len;
            continue;
        }

        // 消息数按对话轮次算；助手消息里带 tool_use / thinking 也算一条消息。
        let is_user = line.contains("\"type\":\"user\"");
        let is_assistant = line.contains("\"type\":\"assistant\"");
        if is_user || is_assistant {
            messages += 1;
            if is_assistant && model.is_none() {
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    model = value
                        .get("message")
                        .and_then(|m| m.get("model"))
                        .and_then(Value::as_str)
                        .map(str::to_string);
                }
            }
            if is_user && title.is_none() {
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    title = extract_text(&value);
                }
            }
            if line.contains("\"type\":\"tool_use\"") || line.contains("\"type\":\"tool_result\"") {
                breakdown.tool += len;
            } else if line.contains("\"thinking\"") {
                breakdown.reasoning += len;
            } else {
                breakdown.text += len;
            }
            continue;
        }
        if line.contains("\"type\":\"tool_result\"") {
            breakdown.tool += len;
            continue;
        }

        breakdown.other += len;
    }

    if parts == 0 {
        return Err("空文件".to_string());
    }

    let mut record = SessionRecord::new(
        crate::util::relative_id(root, path),
        "qoder",
        &path.to_string_lossy(),
    );
    record.directory = directory;
    record.title =
        title.unwrap_or_else(|| crate::util::fallback_title(record.directory.as_deref(), "Qoder"));
    record.created_at = if created > 0 { created } else { file_mtime };
    record.updated_at = if updated > 0 { updated } else { file_mtime };
    record.messages = messages;
    record.parts = parts;
    record.payload_bytes = file_bytes;
    record.store_bytes = file_bytes;
    record.models = model.into_iter().collect();
    record.breakdown = breakdown;
    Ok(record)
}

/// 只从行开头附近取 `"timestamp":"..."`，避免为每行都做完整 JSON 解析。
fn extract_timestamp(line: &str) -> Option<String> {
    let idx = line.find("\"timestamp\"")?;
    let rest = &line[idx..];
    let start = rest.find(':')? + 1;
    let rest = rest[start..].trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let rest = &rest[1..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn extract_text(value: &Value) -> Option<String> {
    let content = value.get("message")?.get("content")?;
    if let Some(text) = content.as_str() {
        return crate::util::make_title(text);
    }
    let mut parts = Vec::new();
    for item in content.as_array()? {
        if item.get("type").and_then(Value::as_str) == Some("text") {
            if let Some(text) = item.get("text").and_then(Value::as_str) {
                parts.push(text.to_string());
            }
        }
    }
    crate::util::make_title(&parts.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_qoder_transcript() {
        let root = std::env::temp_dir().join(format!("asl-qoder-{}", std::process::id()));
        let dir = root.join("d--proj--");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("03adba1a.jsonl");
        let mut file = File::create(&path).unwrap();
        for line in [
            r#"{"type":"workspace-directories","sessionId":"s","directories":["E:\\hover\\runzhouqu"]}"#,
            r#"{"type":"runtime-config","model":"dfmodel","timestamp":1792821916120}"#,
            r#"{"type":"user","uuid":"u1","timestamp":"2026-10-24T06:05:17.095Z","message":{"role":"user","content":[{"type":"text","text":"你先熟悉这个项目"}]}}"#,
            r#"{"type":"assistant","uuid":"a1","timestamp":"2026-10-24T06:05:19.556Z","message":{"role":"assistant","model":"dfmodel","content":[{"type":"tool_use","name":"Bash","input":{}}]}}"#,
        ] {
            writeln!(file, "{line}").unwrap();
        }
        drop(file);

        let record = parse_session(&root, &path).unwrap();
        assert_eq!(record.directory.as_deref(), Some("E:\\hover\\runzhouqu"));
        assert_eq!(record.title, "你先熟悉这个项目");
        assert_eq!(record.messages, 2);
        assert_eq!(record.parts, 4);
        assert_eq!(record.models, vec!["dfmodel".to_string()]);
        assert!(record.breakdown.tool > 0);
        assert_eq!(record.tokens, None, "Qoder 的 usage 字段恒为 0，不应编造 token");

        std::fs::remove_dir_all(&root).ok();
    }
}
