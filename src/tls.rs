use std::io::Read;
#[cfg(any(windows, target_os = "macos"))]
use std::io::Write;
#[cfg(any(windows, target_os = "macos"))]
use std::net::TcpStream;
#[cfg(any(windows, target_os = "macos"))]
use std::time::Duration;

/// 跨平台 HTTPS：Windows 用 native-tls（Schannel，零子进程、零窗口），
/// 其它平台用 curl（后台服务没有闪窗问题，且 cross 容器无 OpenSSL 开发库）。

#[cfg(any(windows, target_os = "macos"))]
pub fn https_get(url: &str) -> Result<(u16, Vec<u8>), String> {
    request_native_tls(url, "GET", &[], &[])
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn https_get(url: &str) -> Result<(u16, Vec<u8>), String> {
    request_curl(url, "GET", &[], &[])
}

#[cfg(any(windows, target_os = "macos"))]
pub fn https_post(url: &str, token_header: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
    request_native_tls(
        url,
        "POST",
        &[
            ("X-Agent-Token", token_header.split_once(": ").map_or(token_header, |(_, v)| v)),
            ("Content-Type", "application/json"),
        ],
        body,
    )
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn https_post(url: &str, token_header: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
    request_curl(url, "POST", &[("header", token_header), ("header", "Content-Type: application/json")], body)
}

#[cfg(any(windows, target_os = "macos"))]
fn request_native_tls(
    url: &str,
    method: &str,
    extra: &[(&str, &str)],
    body: &[u8],
) -> Result<(u16, Vec<u8>), String> {
    use native_tls::TlsConnector;

    let rest = url.strip_prefix("https://").ok_or("仅支持 https")?;
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h.to_string(), format!("/{p}")),
        None => (rest.to_string(), "/".to_string()),
    };
    let address = if host.contains(':') { host.clone() } else { format!("{host}:443") };
    let stream = TcpStream::connect(&address).map_err(|e| format!("无法连接 {address}：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let connector = TlsConnector::new().map_err(|e| format!("初始化 TLS 失败：{e}"))?;
    let mut tls = connector.connect(&host, stream).map_err(|e| format!("TLS 握手失败：{e}"))?;

    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nAccept: */*\r\nConnection: close\r\n");
    for (name, value) in extra {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if !body.is_empty() {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    tls.write_all(request.as_bytes()).map_err(|e| format!("发送请求失败：{e}"))?;
    if !body.is_empty() {
        tls.write_all(body).map_err(|e| format!("发送请求体失败：{e}"))?;
    }
    tls.flush().map_err(|e| format!("刷新请求失败：{e}"))?;
    read_response(&mut tls)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn request_curl(
    url: &str,
    method: &str,
    extra: &[(&str, &str)],
    body: &[u8],
) -> Result<(u16, Vec<u8>), String> {
    use std::process::Command;
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "-o", "-", "-w", "\n%{http_code}", "--max-time", "30", "-X", method]);
    if method == "POST" {
        cmd.arg("-H").arg("Content-Type: application/json");
    }
    for (name, value) in extra {
        if *name == "header" {
            cmd.arg("-H").arg(value);
        }
    }
    if !body.is_empty() {
        let file = std::env::temp_dir().join(format!("asl-post-{}.json", std::process::id()));
        std::fs::write(&file, body).map_err(|e| format!("写临时文件失败：{e}"))?;
        cmd.arg("--data-binary").arg(format!("@{}", file.display()));
        let out = cmd.arg(url).output().map_err(|e| format!("调用 curl 失败：{e}"))?;
        let _ = std::fs::remove_file(&file);
        return parse_curl(out);
    }
    let out = cmd.arg(url).output().map_err(|e| format!("调用 curl 失败：{e}"))?;
    parse_curl(out)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn parse_curl(out: std::process::Output) -> Result<(u16, Vec<u8>), String> {
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", "0"));
    let status = code.trim().parse::<u16>().unwrap_or(0);
    Ok((status, body.as_bytes().to_vec()))
}

#[cfg(any(windows, target_os = "macos"))]
fn read_response<R: Read>(reader: &mut R) -> Result<(u16, Vec<u8>), String> {
    let mut response = Vec::new();
    let mut byte = [0u8; 1];
    let header_end = loop {
        let n = reader.read(&mut byte).map_err(|e| format!("读取响应失败：{e}"))?;
        if n == 0 { return Err("服务端过早关闭连接".to_string()); }
        response.push(byte[0]);
        if response.ends_with(b"\r\n\r\n") { break response.len(); }
        if response.len() > 64 * 1024 { return Err("响应头过大".to_string()); }
    };
    let head = String::from_utf8_lossy(&response[..header_end]).to_string();
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
    let mut body = Vec::new();
    let _ = reader.read_to_end(&mut body);
    Ok((status, body))
}
