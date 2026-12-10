use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::cache::Cache;
use crate::model::{AutostartState, Health, State, Unchanged};
use crate::{autostart, scan};

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

const RESCAN_INTERVAL: Duration = Duration::from_secs(300);

pub struct App {
    pub state: Mutex<State>,
    pub cache: Mutex<Cache>,
    pub wake: Mutex<bool>,
    pub cv: Condvar,
    pub scanning: AtomicBool,
    pub started: Instant,
}

impl App {
    pub fn new(cache: Cache, initial: State) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(initial),
            cache: Mutex::new(cache),
            wake: Mutex::new(false),
            cv: Condvar::new(),
            scanning: AtomicBool::new(false),
            started: Instant::now(),
        })
    }
}

pub fn bind(preferred: u16) -> std::io::Result<(TcpListener, u16)> {
    for candidate in preferred..preferred.saturating_add(10) {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", candidate)) {
            return Ok((listener, candidate));
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AddrInUse,
        format!("端口 {preferred} 起的 10 个端口都被占用"),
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
            let guard = app.wake.lock().unwrap();
            let (mut guard, _) = app
                .cv
                .wait_timeout(guard, RESCAN_INTERVAL)
                .unwrap_or_else(|e| e.into_inner());
            *guard = false;
            drop(guard);
            run_scan(&app);
        }
    });
}

fn request_rescan(app: &App) {
    *app.wake.lock().unwrap() = true;
    app.cv.notify_one();
}

fn run_scan(app: &App) {
    if app.scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    {
        let mut guard = app.state.lock().unwrap();
        guard.scanning = true;
    }
    let mut cache = app.cache.lock().unwrap();
    let state = scan::scan_all(&mut cache);
    cache.save();
    drop(cache);
    *app.state.lock().unwrap() = state;
    app.scanning.store(false, Ordering::SeqCst);
}

fn handle(app: &Arc<App>, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let Ok(reader_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reader_stream);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let target = parts.next().unwrap_or("/").to_string();

    let mut content_length = 0usize;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = header.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(value) = trimmed.to_ascii_lowercase().strip_prefix("content-length:") {
            content_length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }

    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target.as_str(), ""),
    };

    match (method.as_str(), path) {
        ("GET", "/api/health") => {
            let guard = app.state.lock().unwrap();
            let health = Health {
                ok: true,
                version: guard.version,
                scanning: guard.scanning,
            };
            send_json(&mut stream, 200, &health);
        }
        ("GET", "/api/state") => {
            let since = query_value(query, "since").and_then(|v| v.parse::<u64>().ok());
            let guard = app.state.lock().unwrap();
            if since.is_some_and(|since| since == guard.version) {
                send_json(
                    &mut stream,
                    200,
                    &Unchanged {
                        unchanged: true,
                        version: guard.version,
                        scanning: guard.scanning,
                    },
                );
            } else {
                send_json(&mut stream, 200, &*guard);
            }
        }
        ("POST", "/api/rescan") => {
            request_rescan(app);
            send_json(&mut stream, 200, &serde_json::json!({ "ok": true }));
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
                    Err(err) => send_json(
                        &mut stream,
                        500,
                        &AutostartState {
                            enabled: autostart::state().enabled,
                            task: autostart::TASK.to_string(),
                            detail: Some(err),
                        },
                    ),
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
        ("GET", "/api/stats") => {
            let guard = app.state.lock().unwrap();
            send_json(
                &mut stream,
                200,
                &serde_json::json!({
                    "uptime_ms": app.started.elapsed().as_millis() as u64,
                    "version": guard.version,
                    "scanning": guard.scanning,
                    "duration_ms": guard.duration_ms,
                }),
            );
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

fn query_value<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then_some(v)
    })
}

fn lookup_asset(path: &str) -> Option<(&'static [u8], &'static str)> {
    let key = path.trim_start_matches('/');
    let key = if key.is_empty() { "index.html" } else { key };
    if let Some((_, bytes)) = ASSETS.iter().find(|(name, _)| *name == key) {
        return Some((bytes, mime_for(key)));
    }
    // 前端没有路由，但深链接回落到 index.html 更友好
    if !key.contains('.') {
        if let Some((_, bytes)) = ASSETS.iter().find(|(name, _)| *name == "index.html") {
            return Some((bytes, "text/html; charset=utf-8"));
        }
    }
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
    fn serves_index_for_unknown_deep_link() {
        assert!(lookup_asset("/").is_some());
        assert!(lookup_asset("/some/deep/link").is_some());
    }

    #[test]
    fn unknown_asset_extension_is_404() {
        assert!(lookup_asset("/missing.js").is_none());
    }
}

