use std::env;
use std::path::PathBuf;

pub fn home() -> PathBuf {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn local_share() -> PathBuf {
    home().join(".local").join("share")
}

pub fn sqlite_sources() -> Vec<(&'static str, &'static str, PathBuf)> {
    let share = local_share();
    vec![
        (
            "mimocode",
            "MiMo / MiMoCode",
            share.join("mimocode").join("mimocode.db"),
        ),
        (
            "opencode",
            "opencode",
            share.join("opencode").join("opencode.db"),
        ),
        ("kilo", "kilo", share.join("kilo").join("kilo.db")),
    ]
}

pub fn codex_root() -> PathBuf {
    home().join(".codex").join("sessions")
}

pub fn gemini_root() -> PathBuf {
    home().join(".gemini").join("tmp")
}

pub fn claude_root() -> PathBuf {
    home().join(".claude").join("projects")
}

pub fn pi_root() -> PathBuf {
    home().join(".pi").join("agent").join("sessions")
}

pub fn qoder_root() -> PathBuf {
    home().join(".qoder").join("projects")
}

/// Cline 是 VS Code 扩展，任务存在 VS Code 的 globalStorage 里。
pub fn cline_root() -> PathBuf {
    let base = env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join("AppData").join("Roaming"));
    base.join("Code")
        .join("User")
        .join("globalStorage")
        .join("saoudrizwan.claude-dev")
        .join("tasks")
}

pub fn cache_dir() -> PathBuf {
    let base = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join("AppData").join("Local"));
    base.join("agent-session-lens")
}

pub fn cache_file() -> PathBuf {
    cache_dir().join("cache.json")
}
