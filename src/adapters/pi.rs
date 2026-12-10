use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;

use crate::adapters::SourceScan;
use crate::model::{Breakdown, SessionRecord, SourceSummary};
use crate::time::{file_ms, iso_to_ms};

/// Pi 把每个会话写成一个 jsonl：`~/.pi/agent/sessions/<项目 slug>/<时间>_<uuid>.jsonl`。
/// 首行 `type=session` 给 id/cwd/时间；`custom`(customType=tps) 行带每条回复的 token 用量。
pub fn scan(root: &Path) -> SourceScan {
    let started = Instant::now();
    let root_str = root.to_string_lossy().to_string();
    if !root.is_dir() {
        return SourceScan::missing("pi", "Pi", "jsonl", &root_str, "未找到 sessions 目录");
    }

    let files = collect(root);
    let mut summary = SourceSummary::new("pi", "Pi", "jsonl", &root_str);
    summary.status = if files.is_empty() {
        "empty".to_string()
    } else {
        "ok".to_string()
    };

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
    let mut title: Option<String> = None;
    let mut messages = 0u64;
    let mut parts = 0u64;
    let mut tokens: u64 = 0;
    let mut breakdown = Breakdown::default();
    let mut models: Vec<String> = Vec::new();

    for line in reader.lines() {
        let Ok(line) = line else { continue };
        if line.trim().is_empty() {
            continue;
        }
        parts += 1;
        let len = line.len() as u64;

        if parts == 1 {
            if let Ok(value) = serde_json::from_str::<Value>(&line) {
                directory = value
                    .get("cwd")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                created = value
                    .get("timestamp")
                    .and_then(Value::as_str)
                    .and_then(iso_to_ms)
                    .unwrap_or(0);
            }
            breakdown.other += len;
            continue;
        }

        // 消息数按“对话轮次”算：助手消息里常含 thinking / toolCall，但它仍然是一条消息。
        let is_user = line.contains("\"role\":\"user\"");
        let is_assistant = line.contains("\"role\":\"assistant\"");
        if is_user || is_assistant {
            messages += 1;
            if is_user && title.is_none() {
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    title = extract_text(&value);
                }
            }
        }
        if is_user || is_assistant || line.contains("\"role\":\"toolResult\"") {
            if line.contains("\"role\":\"toolResult\"")
                || line.contains("\"type\":\"toolCall\"")
                || line.contains("\"type\":\"toolResult\"")
            {
                breakdown.tool += len;
            } else if line.contains("\"thinking\"") {
                breakdown.reasoning += len;
            } else {
                breakdown.text += len;
            }
            continue;
        }

        // tps 行记录每次回复的 token 用量
        if line.contains("\"customType\":\"tps\"") {
            if let Ok(value) = serde_json::from_str::<Value>(&line) {
                if let Some(total) = value
                    .get("data")
                    .and_then(|d| d.get("tokens"))
                    .and_then(|t| t.get("total"))
                    .and_then(Value::as_u64)
                {
                    tokens += total;
                }
                if let Some(model) = value
                    .get("data")
                    .and_then(|d| d.get("model"))
                    .and_then(|m| m.get("modelId"))
                    .and_then(Value::as_str)
                {
                    push_unique(&mut models, model);
                }
            }
            breakdown.other += len;
            continue;
        }

        if line.contains("\"type\":\"model_change\"") {
            if let Ok(value) = serde_json::from_str::<Value>(&line) {
                if let Some(model) = value.get("modelId").and_then(Value::as_str) {
                    push_unique(&mut models, model);
                }
            }
        }
        breakdown.other += len;
    }

    if parts == 0 {
        return Err("空文件".to_string());
    }

    let mut record = SessionRecord::new(crate::util::relative_id(root, path), "pi", &path.to_string_lossy());
    record.directory = directory;
    record.title = title.unwrap_or_else(|| crate::util::fallback_title(record.directory.as_deref(), "Pi"));
    record.created_at = if created > 0 { created } else { file_mtime };
    record.updated_at = file_mtime.max(created);
    record.messages = messages;
    record.parts = parts;
    record.payload_bytes = file_bytes;
    record.store_bytes = file_bytes;
    record.tokens = if tokens > 0 { Some(tokens) } else { None };
    record.models = models;
    record.breakdown = breakdown;
    Ok(record)
}

fn push_unique(models: &mut Vec<String>, model: &str) {
    if !model.is_empty() && !models.iter().any(|m| m == model) {
        models.push(model.to_string());
    }
}

fn extract_text(value: &Value) -> Option<String> {
    let content = value.get("message")?.get("content")?;
    if let Some(text) = content.as_str() {
        return crate::util::make_title(text);
    }
    let mut parts = Vec::new();
    for item in content.as_array()? {
        if let Some(text) = item.get("text").and_then(Value::as_str) {
            parts.push(text.to_string());
        }
    }
    crate::util::make_title(&parts.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_pi_session_with_tokens() {
        let root = std::env::temp_dir().join(format!("asl-pi-{}", std::process::id()));
        let dir = root.join("--D--proj--");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("2026-12-01T00-00-00-000Z_abc.jsonl");
        let mut file = File::create(&path).unwrap();
        for line in [
            r#"{"type":"session","version":3,"id":"abc","timestamp":"2026-12-01T00:00:00.000Z","cwd":"D:\\proj"}"#,
            r#"{"type":"model_change","id":"m1","timestamp":"2026-12-01T00:00:01.000Z","modelId":"kimi-k3"}"#,
            r#"{"type":"message","id":"u1","timestamp":"2026-12-01T00:00:02.000Z","message":{"role":"user","content":[{"type":"text","text":"帮我看下航线名称存在哪"}]}}"#,
            r#"{"type":"message","id":"a1","timestamp":"2026-12-01T00:00:03.000Z","message":{"role":"assistant","content":[{"type":"thinking","thinking":"先搜代码"},{"type":"text","text":"在 config 里"}]}}"#,
            r#"{"type":"message","id":"t1","timestamp":"2026-12-01T00:00:04.000Z","message":{"role":"toolResult","toolName":"bash","content":[{"type":"text","text":"ok"}]}}"#,
            r#"{"type":"custom","customType":"tps","data":{"model":{"provider":"p","modelId":"kimi-k3"},"tokens":{"input":1000,"output":200,"cacheRead":0,"cacheWrite":0,"total":1200}}}"#,
            r#"{"type":"custom","customType":"tps","data":{"model":{"provider":"p","modelId":"gpt-6"},"tokens":{"input":300,"output":100,"cacheRead":0,"cacheWrite":0,"total":400}}}"#,
        ] {
            writeln!(file, "{line}").unwrap();
        }
        drop(file);

        let record = parse_session(&root, &path).unwrap();
        assert_eq!(record.id, "--D--proj--/2026-12-01T00-00-00-000Z_abc");
        assert_eq!(record.directory.as_deref(), Some("D:\\proj"));
        assert_eq!(record.title, "帮我看下航线名称存在哪");
        assert_eq!(record.messages, 2);
        assert_eq!(record.parts, 7);
        assert_eq!(record.tokens, Some(1600));
        assert_eq!(record.models, vec!["kimi-k3".to_string(), "gpt-6".to_string()]);
        assert!(record.breakdown.tool > 0 && record.breakdown.reasoning > 0);
        assert_eq!(record.store_bytes, record.payload_bytes);

        std::fs::remove_dir_all(&root).ok();
    }
}
