use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use native_tls::TlsConnector;

/// 用系统 TLS（Windows=Schannel, Linux/macOS=OpenSSL/SecurityFramework）发一个 HTTP 请求。
/// 不启动任何子进程，因此 Windows 上不会闪终端窗口，也不依赖机器装了 curl。
pub fn https_request(
    host: &str,
    path: &str,
    method: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> Result<(u16, Vec<u8>), String> {
    let address = if host.contains(':') {
        host.to_string()
    } else {
        format!("{host}:443")
    };
    let stream = TcpStream::connect(&address).map_err(|e| format!("无法连接 {address}：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));

    let connector = TlsConnector::new().map_err(|e| format!("初始化 TLS 失败：{e}"))?;
    let mut tls = connector
        .connect(host, stream)
        .map_err(|e| format!("TLS 握手失败：{e}"))?;

    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nAccept: */*\r\nConnection: close\r\n"
    );
    for (name, value) in extra_headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if !body.is_empty() {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    tls.write_all(request.as_bytes())
        .map_err(|e| format!("发送请求失败：{e}"))?;
    if !body.is_empty() {
        tls.write_all(body).map_err(|e| format!("发送请求体失败：{e}"))?;
    }
    tls.flush().map_err(|e| format!("刷新请求失败：{e}"))?;

    let mut response = Vec::new();
    // 逐字节找到 \r\n\r\n 分割 header / body，避免 read_to_end 在 keep-alive 下卡住
    let mut byte = [0u8; 1];
    let header_end = loop {
        let n = tls.read(&mut byte).map_err(|e| format!("读取响应失败：{e}"))?;
        if n == 0 {
            return Err("服务端过早关闭连接".to_string());
        }
        response.push(byte[0]);
        if response.ends_with(b"\r\n\r\n") {
            break response.len();
        }
        if response.len() > 64 * 1024 {
            return Err("响应头过大".to_string());
        }
    };
    let head = String::from_utf8_lossy(&response[..header_end]).to_string();
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let mut body_out = Vec::new();
    let _ = tls.read_to_end(&mut body_out);
    Ok((status, body_out))
}
