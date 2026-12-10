#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adapters;
mod autostart;
mod cache;
mod http;
mod model;
mod paths;
mod scan;
mod time;
mod util;

use std::io::Write;
use std::process::Command;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut mode = "serve".to_string();
    let mut port = 7878u16;
    let mut open = true;
    let mut delayed = false;

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--once" => mode = "once".to_string(),
            "--serve" => mode = "serve".to_string(),
            "--install-autostart" => mode = "install".to_string(),
            "--remove-autostart" => mode = "remove".to_string(),
            "--delayed" => delayed = true,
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
        _ => run_server(port, open, delayed),
    }
}

fn run_once() {
    let mut cache = cache::Cache::load();
    let state = scan::scan_all(&mut cache);
    cache.save();
    let json = serde_json::to_string_pretty(&state).unwrap_or_else(|_| "{}".to_string());
    println!("{json}");
}

fn run_server(port: u16, open: bool, delayed: bool) {
    if delayed {
        // 开机自启时晚一点再启动，避开登录瞬间的磁盘争抢
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
    let mut cached = cache::Cache::load();
    let initial = scan::state_from_cache(&cached);
    let known = initial.sessions.len();
    let app = http::App::new(std::mem::take(&mut cached), initial);

    let (listener, actual_port) = match http::bind(port) {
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
        let _ = Command::new("cmd").args(["/C", "start", "", url]).status();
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
  agent-session-lens --install-autostart
  agent-session-lens --remove-autostart

说明：
  --serve                 启动本地 Web 服务（默认行为），监听 127.0.0.1
  --port N                指定端口，默认 7878，被占用时顺延
  --no-open               不自动打开浏览器
  --delayed               启动前先等 15 秒（供开机自启使用）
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
