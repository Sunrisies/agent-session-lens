#![allow(dead_code)]
use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use crate::cache::Cache;
use crate::model::AgentReport;

/// agent 模式：本机扫描，把结果定时 POST 到中心服务端。
/// endpoint 形如 `http://127.0.0.1:7878`（也接受 `127.0.0.1:7878`）。
pub fn run(endpoint: &str, token: &str, interval_secs: u64, once: bool) -> ! {
    let endpoint = endpoint.trim_end_matches('/').to_string();
    let device = crate::device::local_name();

    let mut first_run = true;
    loop {
        let mut cache = Cache::load();
        // 首次启动如果缓存是空的，必须先真正扫描一次再上报，
        // 否则服务端会收到一份"0 个会话"的错误快照。
        if first_run && cache.sources.values().all(|entry| entry.sessions.is_empty()) {
            log("缓存为空，先执行一次全量扫描");
            let state = crate::scan::scan_all(&mut cache);
            cache.save();
            first_run = false;
            let report = AgentReport {
                device: device.clone(),
                reported_at: state.scanned_at,
                state,
            };
            match post_report(&endpoint, token, &report) {
                Ok(_) => log(&format!("首次上报 {} 个会话", report.state.totals.sessions)),
                Err(err) => log(&format!("首次上报失败：{err}")),
            }
            thread::sleep(Duration::from_secs(interval_secs.max(30)));
            continue;
        }
        first_run = false;
        let state = crate::scan::scan_all(&mut cache);
        cache.save();

        let report = AgentReport {
            device: device.clone(),
            reported_at: state.scanned_at,
            state,
        };
        match post_report(&endpoint, token, &report) {
            Ok(status) => log(&format!(
                "已上报 {} 个会话到 {endpoint}（HTTP {status}）",
                report.state.totals.sessions
            )),
            Err(err) => log(&format!("上报失败：{err}")),
        }

        if once {
            std::process::exit(0);
        }
        thread::sleep(Duration::from_secs(interval_secs.max(30)));
    }
}

fn post_report(endpoint: &str, token: &str, report: &AgentReport) -> Result<u16, String> {
    let url = format!("{endpoint}/api/ingest");
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .ok_or_else(|| "仅支持 http:// 地址".to_string())?;
    let is_https = url.starts_with("https://");
    let (authority, path) = match rest.split_once('/') {
        Some((host, path)) => (host, format!("/{path}")),
        None => (rest, "/".to_string()),
    };

    // agent 上报到的是中心服务，必须显式指定 Host
    let _ = authority;
    let host_header = endpoint
        .strip_prefix("http://")
        .unwrap_or(endpoint)
        .trim_end_matches('/');

    let body = serde_json::to_vec(report).map_err(|e| format!("序列化失败：{e}"))?;

    if is_https {
        // 标准库没有 TLS； HTTPS 上报交给系统 curl（Linux/macOS 都有，无需新依赖）。
        // body 可能 1.5MB，用临时文件传，避免命令行长度限制。
        let file = std::env::temp_dir().join(format!("asl-report-{}.json", std::process::id()));
        let sink = std::env::temp_dir().join(format!("asl-report-{}.out", std::process::id()));
        std::fs::write(&file, &body).map_err(|e| format!("写临时文件失败：{e}"))?;
        let output = std::process::Command::new("curl")
            .args([
                "-sS", "-o", &sink.to_string_lossy(), "-w", "%{http_code}", "--max-time", "60",
                "-X", "POST",
                "-H", &format!("X-Agent-Token: {token}"),
                "-H", "Content-Type: application/json",
                "--data-binary", &format!("@{}", file.display()),
                &url,
            ])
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

    let mut stream = TcpStream::connect(host_header)
        .map_err(|e| format!("无法连接 {host_header}：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));

    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nX-Agent-Token: {token}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .map_err(|e| format!("发送请求失败：{e}"))?;

    // 只读请求行 + 响应头，再按 Content-Length 读 body；
    // 不用 read_to_string 等 EOF——服务端可能直接 keep-alive 而不主动关闭。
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
    let head = String::from_utf8_lossy(&response[..header_end]);
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let content_len = head
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .and_then(|v| v.trim().parse::<usize>().ok())
        })
        .unwrap_or(0)
        .min(64 * 1024);
    let mut body_buf = vec![0u8; content_len];
    let _ = stream.read_exact(&mut body_buf);
    let response_body = String::from_utf8_lossy(&body_buf);
    if (200..300).contains(&status) {
        Ok(status)
    } else {
        Err(format!("服务端返回 HTTP {status}：{response_body}"))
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
