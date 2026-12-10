use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;

use crate::adapters::SourceScan;
use crate::model::{SessionRecord, SourceSummary};
use crate::time::{file_ms, iso_to_ms};

/// Codex 把每次会话写成一个 `rollout-*.jsonl`，旧的会被压成 `.jsonl.zst`。
/// 注意两个字节口径在这里天然不同：正文取解压后的字节数，落盘取压缩后的文件大小。
pub fn scan(root: &Path) -> SourceScan {
    let started = Instant::now();
    let root_str = root.to_string_lossy().to_string();
    if !root.is_dir() {
        return SourceScan::missing("codex", "Codex", "jsonl", &root_str, "未找到 sessions 目录");
    }

    let files = collect(root);
    let mut summary = SourceSummary::new("codex", "Codex", "jsonl", &root_str);
    summary.status = if files.is_empty() {
        "empty".to_string()
    } else {
        "ok".to_string()
    };

    let mut sessions = Vec::with_capacity(files.len());
    let mut failed = 0usize;
    for path in files {
        match parse_rollout(root, &path) {
            Ok(record) => sessions.push(record),
            // 解压/解码失败也要保留这一条，只是没有元数据，否则用户会以为会话不存在。
            // 空文件例外：它没有任何内容，也没有"占盘"可言。
            Err(_) => {
                let empty = std::fs::metadata(&path).map(|m| m.len() == 0).unwrap_or(true);
                if !empty {
                    failed += 1;
                    sessions.push(unreadable_record(root, &path));
                }
            }
        }
    }
    if failed > 0 {
        summary.note = Some(format!("{failed} 个 rollout 无法解析"));
    }
    summary.db_bytes = sessions.iter().map(|s| s.store_bytes).sum();
    summary.elapsed_ms = started.elapsed().as_millis() as u64;
    SourceScan { summary, sessions }
        .finish()
        .with_thread_deduped_tokens()
}

impl crate::adapters::SourceScan {
    /// Codex 的 token_count 是**线程累计值**：同一线程被切成多个 rollout 文件时，
    /// 后一段的数字包含了前一段，逐条相加会成倍高估。这里按线程取最大值再求和。
    fn with_thread_deduped_tokens(mut self) -> Self {
        let mut per_thread: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
        let mut orphan: u64 = 0;
        for session in &self.sessions {
            match (session.thread_id.as_ref(), session.tokens) {
                (Some(thread), Some(tokens)) => {
                    let slot = per_thread.entry(thread.clone()).or_insert(0);
                    *slot = (*slot).max(tokens);
                }
                (None, Some(tokens)) => orphan += tokens,
                _ => {}
            }
        }
        self.summary.tokens = per_thread.values().sum::<u64>() + orphan;
        self
    }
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
            } else if file_type.is_file() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("rollout-")
                    && (name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
                {
                    out.push(path);
                }
            }
        }
    }
    out.sort();
    out
}

fn parse_rollout(root: &Path, path: &Path) -> Result<SessionRecord, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let disk_bytes = meta.len();
    let updated = file_ms(meta.modified());

    let file = File::open(path).map_err(|e| e.to_string())?;
    let is_zst = path
        .extension()
        .map(|ext| ext.eq_ignore_ascii_case("zst"))
        .unwrap_or(false);
    let mut reader: Box<dyn BufRead> = if is_zst {
        let decoder =
            zstd::stream::read::Decoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
        Box::new(BufReader::with_capacity(1 << 16, decoder))
    } else {
        Box::new(BufReader::with_capacity(1 << 16, file))
    };

    let mut directory: Option<String> = None;
    let mut thread_id: Option<String> = None;
    let mut created = 0i64;
    let mut model: Option<String> = None;
    let mut title: Option<String> = None;
    let mut tokens: Option<u64> = None;
    let mut messages = 0u64;
    let mut lines = 0u64;
    let mut payload_bytes = 0u64;
    let mut breakdown = crate::model::Breakdown::default();

    let mut buf: Vec<u8> = Vec::with_capacity(8192);
    let mut first_line = true;

    loop {
        buf.clear();
        let read = reader
            .read_until(b'\n', &mut buf)
            .map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        lines += 1;
        payload_bytes += buf.len() as u64;
        let prefix = preview(&buf, 640);

        if first_line {
            first_line = false;
            if let Ok(value) = serde_json::from_slice::<Value>(&buf) {
                if let Some(payload) = value.get("payload") {
                    thread_id = payload
                        .get("session_id")
                        .or_else(|| payload.get("id"))
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    directory = payload
                        .get("cwd")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    created = payload
                        .get("timestamp")
                        .and_then(Value::as_str)
                        .and_then(iso_to_ms)
                        .unwrap_or(0);
                }
            }

            // 首行是 session_meta（含 base_instructions 这类系统提示），
            // 它也算正文，归到 other，否则分解合计会小于正文总量。
            breakdown.other += buf.len() as u64;
            continue;
        }

        classify_bytes(&mut breakdown, &prefix, buf.len() as u64);

        if prefix.contains("\"payload\":{\"type\":\"message\"") {
            messages += 1;
        }

        if model.is_none() && prefix.contains("thread_settings_applied") {
            if let Ok(value) = serde_json::from_slice::<Value>(&buf) {
                model = value
                    .get("payload")
                    .and_then(|p| p.get("thread_settings"))
                    .and_then(|s| s.get("model"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
        }

        // token_count 是累计值，后出现的才包含完整用量，所以一直覆盖取最后一个。
        if prefix.contains("\"type\":\"token_count\"") {
            if let Ok(value) = serde_json::from_slice::<Value>(&buf) {
                tokens = value
                    .get("payload")
                    .and_then(|p| p.get("info"))
                    .and_then(|i| i.get("total_token_usage"))
                    .and_then(|t| t.get("total_tokens"))
                    .and_then(Value::as_u64);
            }
        }

        if title.is_none() && prefix.contains("\"role\":\"user\"") {
            if let Ok(value) = serde_json::from_slice::<Value>(&buf) {
                title = extract_user_text(&value);
            }
        }
    }

    if lines == 0 {
        return Err("空文件".to_string());
    }

    let mut record = SessionRecord::new(crate::util::relative_id(root, path), "codex", &path.to_string_lossy());
    record.directory = directory;
    record.title = title.unwrap_or_else(|| crate::util::fallback_title(record.directory.as_deref(), "Codex"));
    record.created_at = if created > 0 { created } else { updated };
    record.updated_at = if updated > 0 { updated } else { created };
    record.messages = messages;
    record.parts = lines;
    record.payload_bytes = payload_bytes;
    record.store_bytes = disk_bytes;
    record.models = model.into_iter().collect();
    record.tokens = tokens;
    record.thread_id = thread_id;
    record.breakdown = breakdown;
    Ok(record)
}

fn preview(buf: &[u8], limit: usize) -> String {
    let slice = &buf[..buf.len().min(limit)];
    String::from_utf8_lossy(slice).to_string()
}

fn classify_bytes(breakdown: &mut crate::model::Breakdown, prefix: &str, len: u64) {
    if prefix.contains("tool_call_output")
        || prefix.contains("function_call")
        || prefix.contains("custom_tool_call")
        || prefix.contains("\"type\":\"tool\"")
    {
        breakdown.tool += len;
    } else if prefix.contains("\"type\":\"reasoning\"") {
        breakdown.reasoning += len;
    } else if prefix.contains("\"payload\":{\"type\":\"message\"") {
        breakdown.text += len;
    } else {
        breakdown.other += len;
    }
}

fn extract_user_text(value: &Value) -> Option<String> {
    let content = value.get("payload")?.get("content")?;
    let mut parts = Vec::new();
    for item in content.as_array()? {
        if let Some(text) = item.get("text").and_then(Value::as_str) {
            parts.push(text.to_string());
        }
    }
    crate::util::make_title(&parts.join("\n"))
}

/// 无法解码的 rollout 仍然要出现在列表里：用户至少能看到它占了多少盘。
fn unreadable_record(root: &Path, path: &Path) -> SessionRecord {
    let meta = std::fs::metadata(path).ok();
    let disk_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta
        .as_ref()
        .map(|m| crate::time::file_ms(m.modified()))
        .unwrap_or(0);

    let mut record = SessionRecord::new(
        crate::util::relative_id(root, path),
        "codex",
        &path.to_string_lossy(),
    );
    record.title = format!("{}（文件无法解析）", crate::util::fallback_title(None, "Codex"));
    record.created_at = mtime;
    record.updated_at = mtime;
    record.store_bytes = disk_bytes;
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fixture(name: &str, lines: &[&str]) -> (std::path::PathBuf, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("asl-codex-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join(name);
        let mut file = File::create(&path).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
        (root, path)
    }

    /// token_count 每轮都会重写累计值，取第一个会系统性低估用量。
    #[test]
    fn keeps_the_last_token_count() {
        let (root, path) = fixture(
            "rollout-a.jsonl",
            &[
                r#"{"type":"session_meta","payload":{"session_id":"s1","cwd":"D:\\proj","timestamp":"2026-12-01T00:00:00.000Z"}}"#,
                r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":100}}}}"#,
                r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":300}}}}"#,
            ],
        );
        let record = parse_rollout(&root, &path).unwrap();
        assert_eq!(record.tokens, Some(300));
        assert_eq!(record.id, "rollout-a");
        assert_eq!(record.directory.as_deref(), Some("D:\\proj"));
        std::fs::remove_dir_all(&root).ok();
    }

    /// zst 损坏时必须保留记录，而不是让会话凭空消失。
    #[test]
    fn keeps_unreadable_rollout_as_record() {
        let (root, path) = fixture("rollout-broken.jsonl.zst", &["not really zstd"]);
        assert!(parse_rollout(&root, &path).is_err());

        let record = unreadable_record(&root, &path);
        assert_eq!(record.id, "rollout-broken");
        assert!(record.title.contains("无法解析"));
        assert_eq!(record.store_bytes, std::fs::metadata(&path).unwrap().len());
        std::fs::remove_dir_all(&root).ok();
    }
}
