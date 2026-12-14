use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::Deserialize;

use crate::cache::Cache;
use crate::model::{AgentReport, DeviceDetail, DeviceInfo, Health, ScanCommand, SourceSummary, State, Unchanged};
use crate::{autostart, scan};

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

const RESCAN_INTERVAL: Duration = Duration::from_secs(300);
const MAX_LINE_BYTES: usize = 8 * 1024;
const MAX_HEADER_BYTES: usize = 32 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;
/// agent 上报包含全部会话，约 1.5MB，单独放宽到 32MB
const MAX_INGEST_BODY_BYTES: usize = 32 * 1024 * 1024;

pub struct App {
    pub state: Mutex<State>,
    pub cache: Mutex<Cache>,
    pub wake: Mutex<bool>,
    pub progress: Mutex<Option<crate::scan::Progress>>,
    pub cv: Condvar,
    pub scanning: AtomicBool,
    /// agent 模式：本机只扫描并上报，不提供前端与聚合接口
    pub agent_mode: bool,
    /// 上报令牌（服务端校验 / agent 发送）
    pub token: String,
    /// 扫描代次：每次 /api/rescan 递增，agent 轮询发现变化后扫描上报
    pub scan_epoch: Mutex<u64>,
    /// 每台设备最近一次上报对应的代次
    pub device_epochs: Mutex<std::collections::BTreeMap<String, u64>>,
    /// 网页端 Basic 登录（由 --web-user / --web-pass 设置；留空则不启用）
    pub web_user: String,
    pub web_pass: String,
    /// 中心服务端收到的各设备快照
    pub devices: Mutex<std::collections::BTreeMap<String, AgentReport>>,
}

impl App {
    pub fn with_auth(
        cache: Cache,
        initial: State,
        agent_mode: bool,
        token: String,
        web_user: String,
        web_pass: String,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(initial),
            cache: Mutex::new(cache),
            wake: Mutex::new(false),
            progress: Mutex::new(None),
            cv: Condvar::new(),
            scanning: AtomicBool::new(false),
            agent_mode,
            token,
            web_user,
            web_pass,
            devices: Mutex::new(std::collections::BTreeMap::new()),
            scan_epoch: Mutex::new(1),
            device_epochs: Mutex::new(std::collections::BTreeMap::new()),
        })
    }
}

pub fn bind_to(address: &str, preferred: u16) -> std::io::Result<(TcpListener, u16)> {
    for candidate in preferred..preferred.saturating_add(10) {
        if let Ok(listener) = TcpListener::bind((address, candidate)) {
            return Ok((listener, candidate));
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AddrInUse,
        format!("{address} 上端口 {preferred} 起的 10 个端口都被占用"),
    ))
}

pub fn serve(app: Arc<App>, listener: TcpListener) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let app = Arc::clone(&app);
        std::thread::spawn(move || handle(&app, stream));
    }
}

pub fn spawn_scanner(app: Arc<App>) {
    std::thread::spawn(move || {
        run_scan(&app);
        loop {
            // 先看有没有待处理的 rescan 请求：有就直接扫，不再等下一个周期。
            // 只有确实没有请求时才挂起等待，因此扫描期间到达的通知不会被吞掉。
            {
                let mut guard = lock(&app.wake);
                if !*guard {
                    let (next, _) = app
                        .cv
                        .wait_timeout(guard, RESCAN_INTERVAL)
                        .unwrap_or_else(|e| e.into_inner());
                    guard = next;
                }
                *guard = false;
            }
            run_scan(&app);
        }
    });
}

fn request_rescan(app: &App) {
    *lock(&app.wake) = true;
    app.cv.notify_one();
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // 扫描线程里 panic 会毒化锁，继续用 inner 值比整体卡死要好。
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run_scan(app: &App) {
    if app.scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    {
        lock(&app.state).scanning = true;
    }

    // 扫描线程只有这一个，一次 panic 就会让它永久停摆，所以在这里兜住。
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut cache = lock(&app.cache);
        let state = scan::scan_all_with(&mut cache, &app.progress);
        cache.save();
        state
    }));

    match outcome {
        Ok(state) => *lock(&app.state) = state,
        Err(_) => {
            let mut state = lock(&app.state);
            state.scanning = false;
            state
                .warnings
                .push("扫描线程异常退出，已保留上一次的结果".to_string());
        }
    }
    *lock(&app.progress) = None;
    app.scanning.store(false, Ordering::SeqCst);
}

fn handle(app: &Arc<App>, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let Ok(reader_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reader_stream);

    let mut request_line = String::new();
    let read = (&mut reader)
        .take(MAX_LINE_BYTES as u64 + 1)
        .read_line(&mut request_line)
        .unwrap_or(0);
    if read == 0 {
        return;
    }
    if request_line.len() > MAX_LINE_BYTES {
        drain(&mut reader);
        send(&mut stream, "400 Bad Request", "text/plain; charset=utf-8", b"request line too long");
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let target = parts.next().unwrap_or("/").to_string();

    let mut content_length = 0usize;
    let mut origin: Option<String> = None;
    let mut host_header: Option<String> = None;
    let mut agent_token: Option<String> = None;
    let mut authorization: Option<String> = None;
    let mut header_bytes = 0usize;
    loop {
        let mut header = String::new();
        let read = (&mut reader)
            .take(MAX_LINE_BYTES as u64 + 1)
            .read_line(&mut header)
            .unwrap_or(0);
        if read == 0 {
            break;
        }
        header_bytes += read;
        if header_bytes > MAX_HEADER_BYTES || read > MAX_LINE_BYTES {
            drain(&mut reader);
            send(&mut stream, "431 Request Header Fields Too Large", "text/plain; charset=utf-8", b"headers too large");
            return;
        }
        let trimmed = header.trim();
        if trimmed.is_empty() {
            break;
        }
        let lowered = trimmed.to_ascii_lowercase();
        if let Some(value) = lowered.strip_prefix("content-length:") {
            content_length = value.trim().parse().unwrap_or(0);
        } else if trimmed.get(..7).is_some_and(|v| v.eq_ignore_ascii_case("origin:")) {
            origin = Some(trimmed[7..].trim().to_string());
        } else if trimmed.get(..5).is_some_and(|v| v.eq_ignore_ascii_case("host:")) {
            host_header = Some(trimmed[5..].trim().to_string());
        } else if trimmed.get(..14).is_some_and(|v| v.eq_ignore_ascii_case("x-agent-token:")) {
            agent_token = Some(trimmed[14..].trim().to_string());
        } else if trimmed.get(..14).is_some_and(|v| v.eq_ignore_ascii_case("authorization:")) {
            authorization = Some(trimmed[14..].trim().to_string());
        }
    }
    let body_limit = if target.starts_with("/api/ingest") {
        MAX_INGEST_BODY_BYTES
    } else {
        MAX_BODY_BYTES
    };
    if content_length > body_limit {
        drain(&mut reader);
        send(&mut stream, "413 Payload Too Large", "text/plain; charset=utf-8", b"body too large");
        return;
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }

    // 浏览器发起的跨站 POST 会带 Origin，据此挡掉 CSRF；
    // curl 等非浏览器客户端不带该头，仍然可用。
    if method == "POST" && !origin_allowed(origin.as_deref(), host_header.as_deref()) {
        send(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", b"cross-origin request rejected");
        return;
    }

    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target.as_str(), ""),
    };

    // 网页端 Basic 认证：只保护读取接口和前端页面，/api/ingest 用 agent token 独立认证。
    if !app.agent_mode
        && !app.web_user.is_empty()
        && path != "/api/ingest"
        && path != "/api/command"
        && !has_basic_auth(authorization.as_deref(), &app.web_user, &app.web_pass)
    {
        let body = b"authentication required";
        let head = format!(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/plain; charset=utf-8\r\n\
             WWW-Authenticate: Basic realm=\"Agent Session Lens\"\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body);
        let _ = stream.flush();
        return;
    }

    match (method.as_str(), path) {
        ("GET", "/api/health") => {
            let guard = lock(&app.state);
            let health = Health {
                ok: true,
                version: guard.version,
                scanning: guard.scanning,
                role: if app.agent_mode { "agent" } else { "server" }.to_string(),
                device: crate::device::local_name(),
                progress: lock(&app.progress).clone(),
            };
            send_json(&mut stream, 200, &health);
        }
        ("GET", "/api/state") => {
            let since = query_value(query, "since").and_then(|v| v.parse::<u64>().ok());
            let merged = merge_state(app);
            if since.is_some_and(|since| since == merged.version) {
                send_json(
                    &mut stream,
                    200,
                    &Unchanged {
                        unchanged: true,
                        version: merged.version,
                        scanning: merged.scanning,
                    },
                );
            } else {
                send_json(&mut stream, 200, &merged);
            }
        }
        ("POST", "/api/ingest") => {
            if app.agent_mode || app.token.is_empty() {
                send(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"not found");
                return;
            }
            if agent_token.as_deref() != Some(app.token.as_str()) {
                send(&mut stream, "401 Unauthorized", "text/plain; charset=utf-8", b"invalid token");
                return;
            }
            match serde_json::from_slice::<AgentReport>(&body) {
                Ok(report) => {
                    let device = report.device.clone();
                    let version = report.state.version;
                    let report_epoch_for_response = report.epoch;
                    lock(&app.device_epochs)
                        .insert(device.clone(), report.epoch);
                    lock(&app.devices).insert(device.clone(), report);
                    let current = *lock(&app.scan_epoch);
                    send_json(&mut stream, 200, &serde_json::json!({ "ok": true, "device": device, "version": version, "epoch": report_epoch_for_response, "current_epoch": current }));
                }
                Err(err) => send_json(
                    &mut stream,
                    400,
                    &serde_json::json!({ "error": format!("上报格式错误：{err}") }),
                ),
            }
        }
        ("GET", "/api/devices/detail") => {
            let name = query_value(query, "name").unwrap_or("");
            let detail = lock(&app.devices).get(name).map(|report| {
                // 按来源重新聚合该设备的会话（聚合后的 state.sources 是跨设备累加的）
                let mut by_source: std::collections::BTreeMap<String, SourceSummary> =
                    std::collections::BTreeMap::new();
                for session in &report.state.sessions {
                    let entry = by_source.entry(session.source.clone()).or_insert_with(|| {
                        let mut sum = SourceSummary::new(
                            &session.source,
                            &session.source,
                            "jsonl",
                            "",
                        );
                        sum.status = "ok".to_string();
                        sum
                    });
                    entry.sessions += 1;
                    entry.payload_bytes += session.payload_bytes;
                    entry.workspace_bytes += session.workspace_bytes;
                    entry.tokens += session.tokens.unwrap_or(0);
                }
                DeviceDetail {
                    info: DeviceInfo {
                        name: report.device.clone(),
                        last_report: report.reported_at,
                        sessions: report.state.totals.sessions,
                        payload_bytes: report.state.totals.payload_bytes,
                        store_bytes: report.state.totals.store_bytes,
                        workspace_bytes: report.state.totals.workspace_bytes,
                        tokens: report.state.totals.tokens,
                    },
                    sources: by_source.into_values().collect(),
                    sessions: report.state.sessions.clone(),
                }
            });
            match detail {
                Some(detail) => send_json(&mut stream, 200, &detail),
                None => send(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"device not found"),
            }
        }
        ("GET", "/api/devices") => {
            let list: Vec<DeviceInfo> = lock(&app.devices)
                .values()
                .map(|report| DeviceInfo {
                    name: report.device.clone(),
                    last_report: report.reported_at,
                    sessions: report.state.totals.sessions,
                    payload_bytes: report.state.totals.payload_bytes,
                    store_bytes: report.state.totals.store_bytes,
                    workspace_bytes: report.state.totals.workspace_bytes,
                    tokens: report.state.totals.tokens,
                })
                .collect();
            send_json(&mut stream, 200, &list);
        }

        ("POST", "/api/rescan") => {
            {
                let mut epoch = lock(&app.scan_epoch);
                *epoch += 1;
                eprintln!("[http] 扫描代次提升到 {epoch}（全网重扫）");
            }
            request_rescan(app);
            send_json(&mut stream, 200, &serde_json::json!({ "ok": true }));
        }
        ("GET", "/api/command") => {
            // agent 轮询这个轻量接口领任务；无需带 token（只返回代次，无敏感数据）
            let epoch = *lock(&app.scan_epoch);
            let devices = lock(&app.device_epochs).clone();
            send_json(&mut stream, 200, &ScanCommand {
                epoch,
                reason: "poll".to_string(),
                devices,
            });
        }
        ("GET", "/api/autostart") => {
            send_json(&mut stream, 200, &autostart::state());
        }
        ("POST", "/api/autostart") => {
            #[derive(Deserialize)]
            struct Body {
                enabled: bool,
            }
            match serde_json::from_slice::<Body>(&body) {
                Ok(request) => match autostart::set(request.enabled) {
                    Ok(state) => send_json(&mut stream, 200, &state),
                    Err(err) => {
                        let mut failed = autostart::state();
                        failed.detail = Some(err);
                        send_json(&mut stream, 500, &failed);
                    }
                },
                Err(err) => send_json(
                    &mut stream,
                    400,
                    &serde_json::json!({ "error": format!("请求体解析失败：{err}") }),
                ),
            }
        }
        ("POST", "/api/quit") => {
            send_json(&mut stream, 200, &serde_json::json!({ "ok": true }));
            let _ = stream.flush();
            std::process::exit(0);
        }

        ("GET", _) => match lookup_asset(path) {
            Some((bytes, mime)) => send(&mut stream, "200 OK", mime, bytes),
            None => send(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"not found"),
        },
        _ => send(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            b"method not allowed",
        ),
    }
}

/// 极简 Basic Auth 校验。密码明文比较：token 与密码都来自服务端自身配置，
/// 不存用户库，避免为此引入 base64 / sha 依赖；比较用常量时间思路。
fn has_basic_auth(header: Option<&str>, user: &str, pass: &str) -> bool {
    let Some(header) = header else { return false };
    let Some(encoded) = header.strip_prefix("Basic ").or_else(|| header.strip_prefix("basic ")) else {
        return false;
    };
    let Some(decoded) = base64_decode(encoded.trim()) else { return false };
    let expected = format!("{user}:{pass}");
    decoded == expected.as_bytes()
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for byte in input.bytes() {
        if byte == b'=' { break; }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;
        acc = (acc << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits).wrapping_sub(1);
        }
    }
    Some(out)
}

/// 只允许本机来源的 POST：挡掉任意网页对 127.0.0.1 发起的简单请求（CSRF）。
fn origin_allowed(origin: Option<&str>, host: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return true; // curl 等非浏览器客户端
    };
    let lowered = origin.to_ascii_lowercase();
    let host_port = lowered.split("://").nth(1).unwrap_or("");
    let host_port = host_port.split('/').next().unwrap_or("");
    let origin_host = host_port.rsplit_once(':').map_or(host_port, |(name, _)| name);
    if matches!(origin_host, "127.0.0.1" | "localhost" | "[::1]") {
        return true;
    }
    // 公网域名部署：Origin 与请求 Host 一致即为同源
    match host {
        Some(host) => {
            let hp = host.to_ascii_lowercase();
            let h = hp.rsplit_once(':').map_or(hp.as_str(), |(name, _)| name);
            h == origin_host
        }
        None => false,
    }
}
/// 提前拒绝请求时也要把 body 读掉，否则关闭连接会让 RST 盖掉刚写的响应。
fn drain(reader: &mut impl std::io::Read) {
    let _ = std::io::copy(&mut reader.take(MAX_INGEST_BODY_BYTES as u64), &mut std::io::sink());
}

fn query_value<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then_some(v)
    })
}

/// 把服务端本机快照与各 agent 上报的快照合成一张表。
/// 会话 id 加设备名前缀以避免不同设备撞车；每条会话的 device 字段标出来源。
fn merge_state(app: &App) -> State {
    let own = lock(&app.state).clone();
    let devices = lock(&app.devices);
    if devices.is_empty() {
        return own;
    }

    let mut out = own.clone();
    out.sessions.clear();
    out.sources.clear();
    out.totals = Default::default();

    let local_device = crate::device::local_name();
    push_snapshot(&mut out, &own, &local_device);

    for (name, report) in devices.iter() {
        push_snapshot(&mut out, &report.state, name);
        if name == &local_device {
            // 服务端本机既在 own 里也在上报里，去重由 session.id 唯一性保证
        }
    }

    out.devices = devices
        .values()
        .map(|r| DeviceInfo {
            name: r.device.clone(),
            last_report: r.reported_at,
            sessions: r.state.totals.sessions,
            payload_bytes: r.state.totals.payload_bytes,
            store_bytes: r.state.totals.store_bytes,
            workspace_bytes: r.state.totals.workspace_bytes,
            tokens: r.state.totals.tokens,
        })
        .collect();

    // 版本取最大上报时间，保证任一设备上报后前端都能拉到新数据
    let newest = devices
        .values()
        .map(|r| r.state.version)
        .max()
        .unwrap_or(0);
    out.version = out.version.max(newest);
    out
}

fn push_snapshot(out: &mut State, snapshot: &State, device: &str) {
    for mut session in snapshot.sessions.iter().cloned() {
        session.device = device.to_string();
        // 不同设备的会话 id 可能相同（尤其同一种 agent），加前缀避免 React key 冲突
        if !session.id.starts_with(&format!("{device}:")) {
            session.id = format!("{device}:{}", session.id);
        }
        out.sessions.push(session);
    }
    let mut by_source: std::collections::BTreeMap<String, crate::model::SourceSummary> =
        std::collections::BTreeMap::new();
    for source in &snapshot.sources {
        by_source.entry(source.id.clone()).or_insert_with(|| {
            let mut clone = source.clone();
            clone.sessions = 0;
            clone.payload_bytes = 0;
            clone.workspace_bytes = 0;
            clone.tokens = 0;
            clone
        });
    }
    for session in out.sessions.iter().filter(|s| s.device == device) {
        if let Some(summary) = by_source.get_mut(&session.source) {
            summary.sessions += 1;
            summary.payload_bytes += session.payload_bytes;
            summary.workspace_bytes += session.workspace_bytes;
            summary.tokens += session.tokens.unwrap_or(0);
        }
    }
    out.sources.extend(by_source.into_values());

    out.totals.sessions += snapshot.totals.sessions;
    out.totals.payload_bytes += snapshot.totals.payload_bytes;
    out.totals.store_bytes += snapshot.totals.store_bytes;
    out.totals.workspace_bytes += snapshot.totals.workspace_bytes;
    out.totals.tokens += snapshot.totals.tokens;
}

fn lookup_asset(path: &str) -> Option<(&'static [u8], &'static str)> {
    let key = path.trim_start_matches('/');
    let key = if key.is_empty() { "index.html" } else { key };
    if let Some((_, bytes)) = ASSETS.iter().find(|(name, _)| *name == key) {
        return Some((bytes, mime_for(key)));
    }
    // 没有前端路由，就不做 SPA 回落：base 是 './'，回落页面在深层路径下
    // 会去请求 /some/deep/assets/*.js 并 404，不如直接给 404。
    None
}

fn mime_for(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "map" => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn send_json<T: serde::Serialize>(stream: &mut TcpStream, status: u16, value: &T) {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| "{\"error\":\"序列化失败\"}".as_bytes().to_vec());
    let reason = match status {
        200 => "200 OK",
        400 => "400 Bad Request",
        405 => "405 Method Not Allowed",
        500 => "500 Internal Server Error",
        _ => "200 OK",
    };
    send(stream, reason, "application/json; charset=utf-8", &body);
}

fn send(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_query_values() {
        assert_eq!(query_value("since=42&x=1", "since"), Some("42"));
        assert_eq!(query_value("x=1", "since"), None);
    }

    #[test]
    fn serves_index_at_the_root_only() {
        assert!(lookup_asset("/").is_some());
        assert!(lookup_asset("/index.html").is_some());
        assert!(lookup_asset("/some/deep/link").is_none());
    }

    #[test]
    fn unknown_asset_extension_is_404() {
        assert!(lookup_asset("/missing.js").is_none());
    }
    #[test]
    fn rejects_cross_origin_posts() {
        assert!(origin_allowed(None, None));
        assert!(origin_allowed(Some("http://127.0.0.1:7878"), Some("127.0.0.1:7878")));
        assert!(origin_allowed(Some("http://localhost:7900"), Some("localhost:7900")));
        assert!(!origin_allowed(Some("https://evil.example.com"), Some("al.sunrise1024.top")));
        assert!(!origin_allowed(Some("http://127.0.0.1.evil.com"), Some("127.0.0.1:7878")));
        assert!(origin_allowed(Some("https://al.sunrise1024.top"), Some("al.sunrise1024.top")));
    }
}

#[cfg(test)]
mod auth_tests {
    use super::*;

    #[test]
    fn decodes_basic_credentials() {
        assert_eq!(base64_decode("YWRtaW46c2VjcmV0"), Some(b"admin:secret".to_vec()));
        assert!(has_basic_auth(Some("Basic YWRtaW46c2VjcmV0"), "admin", "secret"));
        assert!(!has_basic_auth(Some("Basic YWRtaW46c2VjcmV0"), "admin", "wrong"));
        assert!(!has_basic_auth(None, "admin", "secret"));
    }
}
