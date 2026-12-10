/// 各家 agent 都会在用户消息前面塞上下文块（Codex 的附件说明、Gemini 的
/// `<session_context>`、Claude 的环境信息），直接拿来当标题会得到一堆噪音。
pub fn make_title(raw: &str) -> Option<String> {
    let mut text = raw.to_string();

    for tag in ["session_context", "environment_context"] {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        if let (Some(start), Some(end)) = (text.find(&open), text.find(&close)) {
            if end > start {
                let tail = text[end + close.len()..].to_string();
                text = format!("{}{}", &text[..start], tail);
            }
        }
    }

    if let Some(pos) = text.rfind("## My request:") {
        text = text[pos + "## My request:".len()..].to_string();
    }

    text = strip_leading_blocks(&text);

    // <user_query> 这类只脱壳保留内容；斜杠命令、bash 输出这类整体丢弃。
    for tag in ["user_query"] {
        text = text.replace(&format!("<{tag}>"), " ");
        text = text.replace(&format!("</{tag}>"), " ");
    }
    for tag in [
        "command-name",
        "command-message",
        "command-args",
        "local-command-stdout",
        "local-command-stderr",
        "bash-input",
        "bash-stdout",
    ] {
        text = drop_tagged(&text, tag);
    }

    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || is_noisy(&collapsed) {
        return None;
    }
    Some(truncate_chars(&collapsed, 120))
}

/// 注入块的特征：以 Markdown 标题开头的 AGENTS.md/instructions 说明，或者以标签开头的包裹块。
pub fn is_noisy(text: &str) -> bool {
    let trimmed = text.trim_start();
    if trimmed.starts_with('<') {
        return true;
    }
    trimmed.starts_with('#')
        && (trimmed.contains("instructions") || trimmed.contains("AGENTS.md") || trimmed.contains("INSTRUCTIONS"))
}

fn strip_leading_blocks(text: &str) -> String {
    let mut rest = text.trim_start().to_string();
    loop {
        let Some(after_open) = rest.strip_prefix('<') else {
            break;
        };
        let Some(close_bracket) = after_open.find('>') else {
            break;
        };
        let name = &after_open[..close_bracket];
        if name.is_empty() || name.starts_with('/') || name.contains(' ') {
            break;
        }
        let close = format!("</{name}>");
        match rest.find(&close) {
            Some(pos) => {
                rest = rest[pos + close.len()..].trim_start().to_string();
            }
            None => break,
        }
    }
    rest
}

/// JSONL 源的“会话 id”在文件之间并不唯一：Gemini 的所有文件共用一个
/// `sessionId`（如 a2a-server），Codex 一个线程的多个 rollout 分段也会复用 id。
/// 用相对路径当 id 可以保证全局唯一，同时还能看出它来自哪个项目/日期目录。
pub fn relative_id(root: &std::path::Path, path: &std::path::Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let mut text = rel.to_string_lossy().replace('\\', "/");
    for suffix in [".jsonl.zst", ".jsonl"] {
        if let Some(stripped) = text.strip_suffix(suffix) {
            text = stripped.to_string();
            break;
        }
    }
    text
}
pub fn fallback_title(directory: Option<&str>, source_label: &str) -> String {
    directory
        .and_then(|dir| {
            std::path::Path::new(dir)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
        })
        .filter(|name| !name.is_empty())
        .map(|name| format!("{name}（无标题会话）"))
        .unwrap_or_else(|| format!("{source_label} 会话"))
}

pub fn truncate_chars(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((idx, _)) => format!("{}…", &text[..idx]),
        None => text.to_string(),
    }
}

/// 去掉 `<tag>…</tag>` 连同其中的内容（斜杠命令名、bash 回显都属噪音）。
fn drop_tagged(text: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut rest = text.to_string();
    while let (Some(start), Some(end)) = (rest.find(&open), rest.find(&close)) {
        if end < start {
            break;
        }
        let tail = rest[end + close.len()..].to_string();
        rest = format!("{}{}", &rest[..start], tail);
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_codex_request_marker() {
        let raw = "\n# Files mentioned by the user:\n\n## a.png\nImage attachment: true\n\n## My request:\n把首页改成暗色";
        assert_eq!(make_title(raw).as_deref(), Some("把首页改成暗色"));
    }

    #[test]
    fn strips_gemini_session_context() {
        let raw = "<session_context>\nThis is the Gemini CLI.\n</session_context>\n帮我看看这个报错";
        assert_eq!(make_title(raw).as_deref(), Some("帮我看看这个报错"));
    }

    #[test]
    fn strips_claude_command_wrapper() {
        let raw = "<command-name>/clear</command-name><command-args></command-args>  重构  一下";
        assert_eq!(make_title(raw).as_deref(), Some("重构 一下"));
    }

    #[test]
    fn returns_none_for_blank() {
        assert_eq!(make_title("   \n\t "), None);
        assert_eq!(make_title("<session_context>x</session_context>"), None);
    }

    #[test]
    fn truncates_on_char_boundary() {
        let long = "汉".repeat(200);
        let out = make_title(&long).unwrap();
        assert_eq!(out.chars().count(), 121);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn rejects_injected_instruction_blocks() {
        assert_eq!(make_title("# AGENTS.md instructions <INSTRUCTIONS> do things"), None);
        assert_eq!(make_title("<external_codex_apps_open_page>{json}"), None);
        assert_eq!(make_title("<recommended_plugins> Here is a list"), None);
    }

    #[test]
    fn strips_leading_wrapper_and_keeps_request() {
        let raw = "<recommended_plugins>列出插件</recommended_plugins> 帮我修一下登录";
        assert_eq!(make_title(raw).as_deref(), Some("帮我修一下登录"));
    }

    #[test]
    fn fallback_title_uses_directory_name() {
        // Path::file_name 只认当前平台的分隔符，测试要用对应的写法
        let dir = if cfg!(windows) {
            r"D:\project\hover\hover-web"
        } else {
            "/home/u/project/hover-web"
        };
        assert_eq!(
            fallback_title(Some(dir), "Codex"),
            "hover-web（无标题会话）"
        );
        assert_eq!(fallback_title(None, "Gemini CLI"), "Gemini CLI 会话");
    }
    #[test]
    fn relative_id_is_unique_across_directories() {
        let root = std::path::Path::new("root");
        let a = relative_id(root, std::path::Path::new("root/a/chats/session-x.jsonl"));
        let b = relative_id(root, std::path::Path::new("root/b/chats/session-x.jsonl"));
        assert_eq!(a, "a/chats/session-x");
        assert_eq!(b, "b/chats/session-x");
        assert_ne!(a, b);
    }

    #[test]
    fn relative_id_strips_compressed_suffix() {
        let id = relative_id(
            std::path::Path::new("root"),
            std::path::Path::new("root/2026/05/12/rollout-abc.jsonl.zst"),
        );
        assert_eq!(id, "2026/05/12/rollout-abc");
    }
}
