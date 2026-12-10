use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;

use crate::adapters::SourceScan;
use crate::model::{Breakdown, SessionRecord, SourceSummary};
use crate::time::{file_ms, iso_to_ms};

/// Claude Code 的会话是 `~/.claude/projects/<项目 slug>/<uuid>.jsonl`，一行一条记录。
/// 本机上这个目录当前是空的（历史会话已被导入到 mimocode 库），所以这条线路
/// 主要靠单元测试里的样例保证正确性。
pub fn scan(root: &Path) -> SourceScan {
    let started = Instant::now();
    let root_str = root.to_string_lossy().to_string();
    if !root.is_dir() {
        return SourceScan::missing(
            "claude",
            "Claude Code",
            "jsonl",
            &root_str,
            "未找到 projects 目录",
        );
    }

    let files = collect(root);
    let mut summary = SourceSummary::new("claude", "Claude Code", "jsonl", &root_str);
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
    let mut breakdown = Breakdown::default();

    for line in reader.lines() {
        let Ok(line) = line else { continue };
        if line.trim().is_empty() {
            continue;
        }
        parts += 1;
        let len = line.len() as u64;
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            breakdown.other += len;
            continue;
        };


        if directory.is_none() {
            directory = value
                .get("cwd")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        if let Some(stamp) = value.get("timestamp").and_then(Value::as_str) {
            if let Some(ms) = iso_to_ms(stamp) {
                if created == 0 {
                    created = ms;
                }
                updated = updated.max(ms);
            }
        }

        let kind = value.get("type").and_then(Value::as_str).unwrap_or_default();
        if kind == "user" || kind == "assistant" {
            messages += 1;
        }

        if line.contains("\"tool_use\"") || line.contains("\"tool_result\"") {
            breakdown.tool += len;
        } else if line.contains("\"thinking\"") {
            breakdown.reasoning += len;
        } else if kind == "user" || kind == "assistant" {
            breakdown.text += len;
        } else {
            breakdown.other += len;
        }

        if title.is_none() && kind == "user" {
            title = extract_text(&value);
        }
    }

    if parts == 0 {
        return Err("空文件".to_string());
    }


    let mut record = SessionRecord::new(crate::util::relative_id(root, path), "claude", &path.to_string_lossy());
    record.directory = directory;
    record.title = title.unwrap_or_else(|| crate::util::fallback_title(record.directory.as_deref(), "Claude Code"));
    record.created_at = if created > 0 { created } else { file_mtime };
    record.updated_at = if updated > 0 { updated } else { file_mtime };
    record.messages = messages;
    record.parts = parts;
    record.payload_bytes = file_bytes;
    record.store_bytes = file_bytes;
    record.breakdown = breakdown;
    Ok(record)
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

    fn dir_root(path: &std::path::Path) -> &std::path::Path {
        path.parent().unwrap()
    }
    fn write_fixture(name: &str, lines: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("asl-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.jsonl"));
        let mut file = File::create(&path).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
        path
    }

    #[test]
    fn parses_a_claude_transcript() {
        let path = write_fixture("with-session", &[
            r#"{"type":"user","sessionId":"abc-123","cwd":"D:\\proj","timestamp":"2026-12-01T10:00:00.000Z","message":{"role":"user","content":"帮我把首页改成暗色"}}"#,
            r#"{"type":"assistant","sessionId":"abc-123","cwd":"D:\\proj","timestamp":"2026-12-01T10:05:00.000Z","message":{"role":"assistant","content":[{"type":"text","text":"好的"}]}}"#,
            r#"{"type":"user","sessionId":"abc-123","cwd":"D:\\proj","timestamp":"2026-12-01T10:09:00.000Z","message":{"role":"user","content":[{"type":"tool_result","content":"ok"}]}}"#,
        ]);
        let record = parse_session(dir_root(&path), &path).unwrap();
        assert_eq!(record.id, "with-session");
        assert_eq!(record.title, "帮我把首页改成暗色");
        assert_eq!(record.directory.as_deref(), Some("D:\\proj"));
        assert_eq!(record.messages, 3);
        assert_eq!(record.parts, 3);
        assert_eq!(record.created_at, iso_to_ms("2026-12-01T10:00:00.000Z").unwrap());
        assert_eq!(record.updated_at, iso_to_ms("2026-12-01T10:09:00.000Z").unwrap());
        assert!(record.breakdown.tool > 0);
        assert_eq!(record.store_bytes, record.payload_bytes);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn uses_relative_path_as_session_id() {
        let path = write_fixture("d317eee5-698b-472a-b276-a7842d23da51", &[
            r#"{"type":"user","timestamp":"2026-12-01T10:00:00.000Z","message":{"role":"user","content":"hi"}}"#,
        ]);
        let record = parse_session(dir_root(&path), &path).unwrap();
        assert_eq!(record.id, "d317eee5-698b-472a-b276-a7842d23da51");
        std::fs::remove_file(&path).ok();
    }
}


