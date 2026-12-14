#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adapters;
mod agent;
mod autostart;
mod device;
mod cache;
mod http;
mod model;
mod paths;
mod proc;
mod scan;
mod time;
mod tls;
mod util;

use std::io::Write;
use std::process::Command;

fn main() {
    if std::env::args().any(|a| a == "--tls-probe") {
        match crate::tls::https_request("al.sunrise1024.top", "/api/command", "GET", &[], &[]) {
            Ok((status, body)) => { println!("TLS OK status={status} body={}", &String::from_utf8_lossy(&body)[..body.len().min(100)]); }
            Err(err) => println!("TLS ERR {err}"),
        }
        return;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut mode = "serve".to_string();
    let mut port = 7878u16;
    let mut open = true;
    let mut delayed = false;
    let mut agent_endpoint = String::new();
    let mut agent_token = String::new();
    let mut web_user = String::new();
    let mut web_pass = String::new();
    let mut bind_addr = "127.0.0.1".to_string();

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--once" => mode = "once".to_string(),
            "--serve" => mode = "serve".to_string(),
            "--install-autostart" => mode = "install".to_string(),
            "--remove-autostart" => mode = "remove".to_string(),
            "--delayed" => delayed = true,
            "--agent" => {
                mode = "agent".to_string();
                if let Some(next) = args.get(index + 1) {
                    if !next.starts_with("--") {
                        agent_endpoint = next.clone();
                        index += 1;
                    }
                }
            }
            "--server" => {
                mode = "serve".to_string();
                if let Some(next) = args.get(index + 1) {
                    if !next.starts_with("--") {
                        let _ = next;
                        index += 1;
                    }
                }
            }
            "--token" => {
                index += 1;
                agent_token = args.get(index).cloned().unwrap_or_default();
            }
            "--bind" => {
                index += 1;
                bind_addr = args.get(index).cloned().unwrap_or_else(|| "127.0.0.1".to_string());
            }
            "--web-user" => {
                index += 1;
                web_user = args.get(index).cloned().unwrap_or_default();
            }
            "--web-pass" => {
                index += 1;
                web_pass = args.get(index).cloned().unwrap_or_default();
            }
            "--open" => open = true,
            "--no-open" => open = false,
            "--port" => {
                index += 1;
                port = args
                    .get(index)
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(7878);
            }
            "--help" | "-h" => {
                print_help();
                return;
            }
            other => {
                eprintln!("未知参数：{other}");
                print_help();
                std::process::exit(2);
            }
        }
        index += 1;
    }

    match mode.as_str() {
        "once" => run_once(),
        "agent" => {
            if agent_endpoint.is_empty() {
                agent_endpoint = std::env::var("ASL_SERVER")
                    .unwrap_or_else(|_| "http://127.0.0.1:7878".to_string());
            }
            if agent_token.is_empty() {
                agent_token = std::env::var("ASL_TOKEN").unwrap_or_default();
            }
            agent::run(&agent_endpoint, &agent_token, false);
        }
        "install" => match autostart::set(true) {
            Ok(state) => log(&format!("开机自启已启用（任务 {}）", state.task)),
            Err(err) => {
                log(&format!("启用开机自启失败：{err}"));
                std::process::exit(1);
            }
        },
        "remove" => match autostart::set(false) {
            Ok(state) => log(&format!("开机自启已关闭（任务 {}）", state.task)),
            Err(err) => {
                log(&format!("关闭开机自启失败：{err}"));
                std::process::exit(1);
            }
        },
        _ => {
            let token = if agent_token.is_empty() {
                std::env::var("ASL_TOKEN").unwrap_or_default()
            } else {
                agent_token
            };
            if web_user.is_empty() { web_user = std::env::var("ASL_WEB_USER").unwrap_or_default(); }
            if web_pass.is_empty() { web_pass = std::env::var("ASL_WEB_PASS").unwrap_or_default(); }
            run_server_with_auth_bind(&bind_addr, port, open, delayed, token, web_user, web_pass);
        }
    }
}

fn run_once() {
    let mut cache = cache::Cache::load();
    let state = scan::scan_all(&mut cache);
    cache.save();
    let json = serde_json::to_string_pretty(&state).unwrap_or_else(|_| "{}".to_string());
    println!("{json}");
}

fn run_server_with_auth_bind(bind: &str, port: u16, open: bool, delayed: bool, token: String, web_user: String, web_pass: String) {
    if delayed {
        // 开机自启时晚一点再启动，避开登录瞬间的磁盘争抢
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
    let mut cached = cache::Cache::load();
    let initial = scan::state_from_cache(&cached);
    let known = initial.sessions.len();
    let app = http::App::with_auth(std::mem::take(&mut cached), initial, false, token, web_user, web_pass);

    let (listener, actual_port) = match http::bind_to(bind, port) {
        Ok(bound) => bound,
        Err(err) => {
            log(&format!("无法监听端口：{err}"));
            std::process::exit(1);
        }
    };

    let url = format!("http://127.0.0.1:{actual_port}/");
    log(&format!(
        "Agent 会话总览已启动：{url}（缓存中 {known} 个会话，正在后台重扫）"
    ));

    http::spawn_scanner(std::sync::Arc::clone(&app));
    if open {
        open_browser(&url);
    }
    http::serve(app, listener);
}

fn open_browser(url: &str) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", url]);
        crate::proc::no_window(&mut cmd);
        let _ = cmd.status();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).status();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).status();
    }
}

fn print_help() {
    println!(
        "Agent 会话总览（agent-session-lens）

用法：
  agent-session-lens [--serve] [--port N] [--no-open]
  agent-session-lens --once
  agent-session-lens --agent http://服务端:7878 --token xxx [--interval 秒]
  agent-session-lens --serve --token xxx       （中心服务端，启用上报令牌）
  agent-session-lens --install-autostart
  agent-session-lens --remove-autostart

说明：
  --serve                 启动本地 Web 服务（默认行为），监听 127.0.0.1
  --port N                指定端口，默认 7878，被占用时顺延
  --no-open               不自动打开浏览器
  --delayed               启动前先等 15 秒（供开机自启使用）
  --agent <url>           作为采集客户端运行，定时上报到中心服务端
  --server                显式作为中心服务端运行（默认）
  --token <token>         上报令牌：服务端设置后，客户端必须带同一个
  --bind <ip>             监听地址，默认 127.0.0.1；容器场景可用 0.0.0.0
  --web-user / --web-pass 网页端 Basic 登录账号密码（也可用 ASL_WEB_USER / ASL_WEB_PASS）
  --once                  扫描一次并把结果以 JSON 打到标准输出
  --install-autostart     写入 HKCU Run 键，登录时自动启动
  --remove-autostart      移除该自启项"
    );
}

/// 服务端以 GUI 子系统发布（避免开机自启时闪出黑窗），所以日志写文件。
fn log(message: &str) {
    let line = format!("[{}] {message}", time::now_ms());
    #[cfg(debug_assertions)]
    {
        println!("{line}");
    }
    let dir = paths::cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("app.log"))
    {
        let _ = writeln!(file, "{line}");
    }
}
