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
            Err(_) => failed += 1,
        }
    }
    if failed > 0 {
        summary.note = Some(format!("{failed} 个 rollout 无法解析"));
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

        if tokens.is_none() && prefix.contains("\"type\":\"token_count\"") {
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


