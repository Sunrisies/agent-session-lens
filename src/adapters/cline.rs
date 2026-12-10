use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;

use crate::adapters::SourceScan;
use crate::model::{Breakdown, SessionRecord, SourceSummary};
use crate::time::file_ms;

/// Cline（VS Code 扩展）把每个任务存成一个目录：
/// `%APPDATA%\Code\User\globalStorage\saoudrizwan.claude-dev\tasks\<epoch_ms>\`
/// 里面 `api_conversation_history.json` 是对话（带 token 用量），`ui_messages.json` 是界面事件。
/// 任务目录名就是创建时间戳；工作目录只写在首条消息的 environment_details 文本里。
pub fn scan(root: &Path) -> SourceScan {
    let started = Instant::now();
    let root_str = root.to_string_lossy().to_string();
    if !root.is_dir() {
        return SourceScan::missing(
            "cline",
            "Cline",
            "jsonl",
            &root_str,
            "未找到 tasks 目录（可能没装 Cline 扩展）",
        );
    }

    let tasks = collect(root);
    let mut summary = SourceSummary::new("cline", "Cline", "jsonl", &root_str);
    summary.status = if tasks.is_empty() {
        "empty".to_string()
    } else {
        "ok".to_string()
    };
    if tasks.is_empty() {
        summary.note = Some("目录存在但没有任务".to_string());
    }

    let mut sessions = Vec::with_capacity(tasks.len());
    let mut failed = 0usize;
    for dir in tasks {
        match parse_task(root, &dir) {
            Ok(record) => sessions.push(record),
            Err(_) => failed += 1,
        }
    }
    if failed > 0 {
        summary.note = Some(format!("{failed} 个任务无法解析"));
    }
    summary.db_bytes = sessions.iter().map(|s| s.store_bytes).sum();
    summary.elapsed_ms = started.elapsed().as_millis() as u64;
    SourceScan { summary, sessions }.finish()
}

fn collect(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|entry| entry.path())
        .collect();
    out.sort();
    out
}

fn parse_task(root: &Path, dir: &Path) -> Result<SessionRecord, String> {
    let (payload_bytes, newest) = dir_footprint(dir);
    let history_path = dir.join("api_conversation_history.json");
    let history_text = fs::read_to_string(&history_path).map_err(|e| e.to_string())?;
    let history: Vec<Value> = serde_json::from_str(&history_text).map_err(|e| e.to_string())?;
    if history.is_empty() {
        return Err("空对话".to_string());
    }

    let mut messages = 0u64;
    let mut tokens: u64 = 0;
    let mut title: Option<String> = None;
    let mut directory: Option<String> = None;
    let mut models: Vec<String> = Vec::new();
    let mut breakdown = Breakdown::default();

    for entry in &history {
        let role = entry.get("role").and_then(Value::as_str).unwrap_or_default();
        if role == "user" || role == "assistant" {
            messages += 1;
        }
        if let Some(usage) = entry.get("metrics").and_then(|m| m.get("tokens")) {
            tokens += usage.get("prompt").and_then(Value::as_u64).unwrap_or(0)
                + usage.get("completion").and_then(Value::as_u64).unwrap_or(0);
        }
        if let Some(model) = entry
            .get("modelInfo")
            .and_then(|m| m.get("modelId"))
            .and_then(Value::as_str)
        {
            if !models.iter().any(|m| m == model) {
                models.push(model.to_string());
            }
        }

        let Some(content) = entry.get("content").and_then(Value::as_array) else {
            continue;
        };
        for block in content {
            let len = serde_json::to_string(block).map(|s| s.len() as u64).unwrap_or(0);
            match block.get("type").and_then(Value::as_str).unwrap_or_default() {
                "tool_use" | "tool_result" => breakdown.tool += len,
                "thinking" | "reasoning" => breakdown.reasoning += len,
                "text" => {
                    breakdown.text += len;
                    if title.is_none() && role == "user" {
                        if let Some(text) = block.get("text").and_then(Value::as_str) {
                            title = make_task_title(text);
                            if directory.is_none() {
                                directory = extract_cwd(text);
                            }
                        }
                    }
                }
                _ => breakdown.other += len,
            }
        }
    }

    let task_id = dir
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let created = task_id.parse::<i64>().unwrap_or(0);

    let parts = fs::read_to_string(dir.join("ui_messages.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<Value>>(&text).ok())
        .map(|list| list.len() as u64)
        .unwrap_or(messages);

    let mut record = SessionRecord::new(
        crate::util::relative_id(root, dir),
        "cline",
        &dir.to_string_lossy(),
    );
    record.directory = directory;
    record.title =
        title.unwrap_or_else(|| crate::util::fallback_title(record.directory.as_deref(), "Cline"));
    record.created_at = created;
    record.updated_at = newest.max(created);
    record.messages = messages;
    record.parts = parts;
    record.payload_bytes = payload_bytes;
    record.store_bytes = payload_bytes;
    record.tokens = if tokens > 0 { Some(tokens) } else { None };
    record.models = models;
    record.breakdown = breakdown;
    Ok(record)
}

fn dir_footprint(dir: &Path) -> (u64, i64) {
    let mut total = 0u64;
    let mut newest = 0i64;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total += meta.len();
                }
                newest = newest.max(file_ms(meta.modified()));
            }
        }
    }
    (total, newest)
}

/// Cline 的首条消息形如 `<task>…</task><environment_details>…Current Working Directory (d:/x)…</environment_details>`。
fn make_task_title(text: &str) -> Option<String> {
    let mut body = text;
    if let Some(start) = body.find("<task>") {
        body = &body[start + "<task>".len()..];
    }
    if let Some(end) = body.find("</task>") {
        body = &body[..end];
    }
    crate::util::make_title(body)
}

fn extract_cwd(text: &str) -> Option<String> {
    let marker = "Current Working Directory (";
    let start = text.find(marker)? + marker.len();
    let rest = &text[start..];
    let end = rest.find(')')?;
    let path = rest[..end].trim();
    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_cline_task() {
        let root = std::env::temp_dir().join(format!("asl-cline-{}", std::process::id()));
        let dir = root.join("1766054805100");
        fs::create_dir_all(&dir).unwrap();

        let first_user = "<task>把首页改成暗色</task><environment_details>\n# VSCode Visible Files\n\n# Current Working Directory (d:/project/hover/hover-web) Files\n</environment_details>";
        let history = serde_json::json!([
            {"role": "user", "content": [{"type": "text", "text": first_user}]},
            {"role": "assistant", "content": [
                {"type": "thinking", "thinking": "先看样式"},
                {"type": "tool_use", "name": "read_file", "input": {}}
            ], "modelInfo": {"modelId": "mimo-v2-flash"}, "metrics": {"tokens": {"prompt": 1000, "completion": 200}}},
            {"role": "user", "content": [{"type": "tool_result", "content": "ok"}]}
        ]);
        let mut file = fs::File::create(dir.join("api_conversation_history.json")).unwrap();
        file.write_all(history.to_string().as_bytes()).unwrap();
        drop(file);
        fs::write(dir.join("ui_messages.json"), "[{},{},{}]").unwrap();

        let record = parse_task(&root, &dir).unwrap();
        assert_eq!(record.id, "1766054805100");
        assert_eq!(record.title, "把首页改成暗色");
        assert_eq!(record.directory.as_deref(), Some("d:/project/hover/hover-web"));
        assert_eq!(record.messages, 3);
        assert_eq!(record.parts, 3);
        assert_eq!(record.tokens, Some(1200));
        assert_eq!(record.models, vec!["mimo-v2-flash".to_string()]);
        assert_eq!(record.created_at, 1766054805100);
        assert!(record.breakdown.tool > 0 && record.breakdown.reasoning > 0);
        assert!(record.store_bytes > 0);

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn extracts_cwd_and_title_from_wrapped_text() {
        let text = "<task>修一下登录</task><environment_details># Current Working Directory (E:\\proj) Files</environment_details>";
        assert_eq!(make_task_title(text).as_deref(), Some("修一下登录"));
        assert_eq!(extract_cwd(text).as_deref(), Some("E:\\proj"));
    }
}
