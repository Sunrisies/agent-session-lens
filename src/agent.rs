#![allow(dead_code)]
use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use crate::cache::Cache;
use crate::model::{AgentReport, ScanCommand};

/// agent 模式：不再自行定时扫描，而是轮询服务端的扫描代次；
/// 只有服务端（网页点重新扫描）把代次提高时才扫一次并上报。
/// endpoint 形如 `https://al.sunrise1024.top`。
pub fn run(endpoint: &str, token: &str, once: bool) -> ! {
    let endpoint = endpoint.trim_end_matches('/').to_string();
    let device = crate::device::local_name();
    let poll_secs = 10u64;

    loop {
        match fetch_command(&endpoint) {
            Ok(command) => {
                let last_done = load_last_epoch();
                // 服务端重启后 epoch 会重新计数；若本地值反而更大，说明是旧代次，
                // 重置为 0 让本轮扫描照常进行，否则客户端会永久"认为已完成"而不再上报。
                let last_done = if last_done > command.epoch { 0 } else { last_done };
                // 首次启动（last_done=0）或服务端点了重新扫描（epoch 提升）才扫描
                if command.epoch > last_done {
                    log(&format!(
                        "收到扫描指令 epoch={}（已完成 {last_done}），开始扫描",
                        command.epoch
                    ));

                    let mut cache = Cache::load();
                    let state = crate::scan::scan_all(&mut cache);
                    cache.save();

                    let report = AgentReport {
                        device: device.clone(),
                        reported_at: state.scanned_at,
                        epoch: command.epoch,
                        state,
                    };
                    match post_report(&endpoint, token, &report) {
                        Ok(status) => {
                            save_last_epoch(command.epoch);
                            log(&format!(
                                "已上报 {} 个会话到 {endpoint}（HTTP {status}, epoch={}）",
                                report.state.totals.sessions, report.epoch
                            ));
                            if once {
                                std::process::exit(0);
                            }
                        }
                        Err(err) => log(&format!("上报失败：{err}（下轮重试）")),
                    }
                }
            }
            Err(err) => log(&format!("获取扫描指令失败：{err}")),
        }
        thread::sleep(Duration::from_secs(poll_secs));
    }
}

fn last_epoch_file() -> std::path::PathBuf {
    crate::paths::cache_dir().join("agent-epoch.txt")
}

fn load_last_epoch() -> u64 {
    std::fs::read_to_string(last_epoch_file())
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

fn save_last_epoch(epoch: u64) {
    let path = last_epoch_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, epoch.to_string());
}

/// 轻量 GET /api/command：只返回代次，1.5MB 的会话数据不走这里。
fn fetch_command(endpoint: &str) -> Result<ScanCommand, String> {
    let url = format!("{endpoint}/api/command");
    if url.starts_with("https://") {
        let mut cmd = std::process::Command::new("curl");
        cmd.args(["-sS", "--max-time", "20", &url]);
        crate::proc::no_window(&mut cmd);
        let output = cmd.output()
            .map_err(|e| format!("调用 curl 失败：{e}"))?;
        let payload = output.stdout.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&output.stdout);
        if payload.iter().all(|b| b.is_ascii_whitespace()) {
            return Err("扫描指令为空，稍后重试".to_string());
        }
        return serde_json::from_slice(payload)
            .map_err(|e| format!("解析扫描指令失败：{e}"));
    }
    let rest = url.strip_prefix("http://").ok_or("仅支持 http(s) 地址")?;
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let mut stream =
        TcpStream::connect(host).map_err(|e| format!("无法连接 {host}：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("发送请求失败：{e}"))?;
    let mut response = Vec::new();
    let mut byte = [0u8; 1];
    let header_end = loop {
        let n = stream.read(&mut byte).map_err(|e| format!("读取响应失败：{e}"))?;
        if n == 0 {
            return Err("服务端过早关闭连接".to_string());
        }
        response.push(byte[0]);
        if response.ends_with(b"\r\n\r\n") {
            break response.len();
        }
        if response.len() > 32 * 1024 {
            return Err("响应头过大".to_string());
        }
    };
    let mut body = Vec::new();
    let _ = stream.read_to_end(&mut body);
    let _ = header_end;
    serde_json::from_slice(&body).map_err(|e| format!("解析扫描指令失败：{e}"))
}

fn post_report(endpoint: &str, token: &str, report: &AgentReport) -> Result<u16, String> {
    let url = format!("{endpoint}/api/ingest");
    let is_https = url.starts_with("https://");
    let body = serde_json::to_vec(report).map_err(|e| format!("序列化失败：{e}"))?;

    if is_https {
        let file = std::env::temp_dir().join(format!("asl-report-{}.json", std::process::id()));
        let sink = std::env::temp_dir().join(format!("asl-report-{}.out", std::process::id()));
        std::fs::write(&file, &body).map_err(|e| format!("写临时文件失败：{e}"))?;
        let mut cmd = std::process::Command::new("curl");
        cmd.args([
                "-sS",
                "-o",
                &sink.to_string_lossy(),
                "-w",
                "%{http_code}",
                "--max-time",
                "60",
                "-X",
                "POST",
                "-H",
                &format!("X-Agent-Token: {token}"),
                "-H",
                "Content-Type: application/json",
                "--data-binary",
                &format!("@{}", file.display()),
                &url,
            ]);
        crate::proc::no_window(&mut cmd);
        let output = cmd
            .output()
            .map_err(|e| format!("调用 curl 失败（请安装 curl）：{e}"))?;
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&sink);
        let code = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let status = code.parse::<u16>().unwrap_or(0);
        if (200..300).contains(&status) {
            return Ok(status);
        }
        return Err(format!(
            "HTTPS 上报失败：HTTP {} {}",
            code,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let rest = url.strip_prefix("http://").ok_or("仅支持 http:// 地址")?;
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let mut stream =
        TcpStream::connect(host).map_err(|e| format!("无法连接 {host}：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nX-Agent-Token: {token}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|e| format!("发送请求失败：{e}"))?;
    let mut response = Vec::new();
    let mut byte = [0u8; 1];
    let header_end = loop {
        let n = stream
            .read(&mut byte)
            .map_err(|e| format!("读取响应失败：{e}"))?;
        if n == 0 {
            return Err("服务端过早关闭连接".to_string());
        }
        response.push(byte[0]);
        if response.ends_with(b"\r\n\r\n") {
            break response.len();
        }
        if response.len() > 32 * 1024 {
            return Err("响应头过大".to_string());
        }
    };
    let head = String::from_utf8_lossy(&response[..header_end]);
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if (200..300).contains(&status) {
        Ok(status)
    } else {
        Err(format!("服务端返回 HTTP {status}"))
    }
}

fn log(message: &str) {
    let line = format!("[agent {}] {message}", crate::time::now_ms());
    println!("{line}");
    let dir = crate::paths::cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("agent.log"))
    {
        let _ = writeln!(file, "{line}");
    }
}
