use std::env;
use std::path::PathBuf;

pub fn home() -> PathBuf {
    if let Some(value) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
        return PathBuf::from(value);
    }
    // systemd 服务里常常没有 HOME 环境变量（实测树莓派就是这样），
    // 回退到当前工作目录会去找 /./.pi，导致扫描结果全是 0。
    // Unix 上从 /etc/passwd 按 uid 查真实 home。
    #[cfg(unix)]
    {
        if let Ok(name) = env::var("USER") {
            if let Ok(passwd) = std::fs::read_to_string("/etc/passwd") {
                for line in passwd.lines() {
                    let fields: Vec<&str> = line.split(':').collect();
                    if fields.len() > 5 && fields[0] == name {
                        return PathBuf::from(fields[5]);
                    }
                }
            }
        }
    }
    PathBuf::from(".")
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

pub fn dsh_root() -> PathBuf {
    home().join(".dsh").join("sessions")
}

pub fn pi_root() -> PathBuf {
    home().join(".pi").join("agent").join("sessions")
}

pub fn qoder_root() -> PathBuf {
    home().join(".qoder").join("projects")
}

/// Cline 是 VS Code 扩展，任务存在 VS Code 的 globalStorage 里，各平台路径不同。
pub fn cline_root() -> PathBuf {
    let base = if cfg!(windows) {
        env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join("AppData").join("Roaming"))
            .join("Code")
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support").join("Code")
    } else {
        home().join(".config").join("Code")
    };
    base.join("User")
        .join("globalStorage")
        .join("saoudrizwan.claude-dev")
        .join("tasks")
}

pub fn cache_dir() -> PathBuf {
    // Windows 用 LOCALAPPDATA；Unix 按 XDG 落到 ~/.local/share
    if let Some(base) = env::var_os("LOCALAPPDATA") {
        return PathBuf::from(base).join("agent-session-lens");
    }
    if let Some(base) = env::var_os("XDG_STATE_HOME") {
        return PathBuf::from(base).join("agent-session-lens");
    }
    local_share().join("agent-session-lens")
}

pub fn cache_file() -> PathBuf {
    cache_dir().join("cache.json")
}
