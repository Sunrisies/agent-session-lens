use crate::model::AutostartState;

pub const TASK: &str = "AgentSessionLens";

#[cfg(windows)]
mod imp {
    use super::TASK;
    use crate::model::AutostartState;
    use std::process::Command;

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn mechanism() -> &'static str {
        "HKCU 注册表 Run 键，登录时启动"
    }

    pub fn state() -> AutostartState {
        let enabled = Command::new("reg")
            .args(["query", RUN_KEY, "/v", TASK])
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);
        super::build(enabled, None)
    }

    pub fn set(enabled: bool) -> Result<AutostartState, String> {
        let output = if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("无法取得自身路径：{e}"))?;
            let value = format!("\"{}\" --serve --delayed --no-open", exe.display());
            Command::new("reg")
                .args([
                    "add", RUN_KEY, "/v", TASK, "/t", "REG_SZ", "/d", &value, "/f",
                ])
                .output()
        } else {
            Command::new("reg")
                .args(["delete", RUN_KEY, "/v", TASK, "/f"])
                .output()
        }
        .map_err(|e| format!("无法执行 reg.exe：{e}"))?;

        let current = state();
        if current.enabled == enabled {
            return Ok(current);
        }
        Err(format!(
            "写入注册表失败（退出码 {}），请确认当前用户有 HKCU 写权限",
            output.status.code().unwrap_or(-1)
        ))
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::TASK;
    use crate::model::AutostartState;
    use std::path::PathBuf;

    fn desktop_file() -> PathBuf {
        crate::paths::home()
            .join(".config")
            .join("autostart")
            .join(format!("{}.desktop", TASK.to_lowercase()))
    }

    pub fn mechanism() -> &'static str {
        "XDG autostart（~/.config/autostart），登录桌面会话时启动"
    }

    pub fn state() -> AutostartState {
        super::build(desktop_file().is_file(), None)
    }

    pub fn set(enabled: bool) -> Result<AutostartState, String> {
        let path = desktop_file();
        if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("无法取得自身路径：{e}"))?;
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("无法创建 autostart 目录：{e}"))?;
            }
            let body = format!(
                "[Desktop Entry]\nType=Application\nName=Agent Session Lens\n\
                 Comment=Local read-only overview of AI agent sessions\n\
                 Exec=\"{}\" --serve --delayed --no-open\n\
                 Terminal=false\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            );
            std::fs::write(&path, body).map_err(|e| format!("写入 {} 失败：{e}", path.display()))?;
        } else if path.exists() {
            std::fs::remove_file(&path).map_err(|e| format!("删除 {} 失败：{e}", path.display()))?;
        }
        Ok(state())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::TASK;
    use crate::model::AutostartState;
    use std::path::PathBuf;
    use std::process::Command;

    const LABEL: &str = "com.agentsessionlens.app";

    fn plist_path() -> PathBuf {
        crate::paths::home()
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{LABEL}.plist"))
    }

    pub fn mechanism() -> &'static str {
        "LaunchAgent（~/Library/LaunchAgents），登录时启动"
    }

    pub fn state() -> AutostartState {
        super::build(plist_path().is_file(), None)
    }

    pub fn set(enabled: bool) -> Result<AutostartState, String> {
        let path = plist_path();
        if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("无法取得自身路径：{e}"))?;
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("无法创建 LaunchAgents 目录：{e}"))?;
            }
            let body = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
                 \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\">\n<dict>\n\
                 <key>Label</key><string>{LABEL}</string>\n\
                 <key>ProgramArguments</key>\n<array>\n\
                 <string>{}</string><string>--serve</string>\
                 <string>--delayed</string><string>--no-open</string>\n</array>\n\
                 <key>RunAtLoad</key><true/>\n</dict>\n</plist>\n",
                exe.display()
            );
            std::fs::write(&path, body).map_err(|e| format!("写入 {} 失败：{e}", path.display()))?;
            let _ = Command::new("launchctl").args(["load", "-w"]).arg(&path).status();
        } else {
            if path.exists() {
                let _ = Command::new("launchctl").args(["unload", "-w"]).arg(&path).status();
                std::fs::remove_file(&path)
                    .map_err(|e| format!("删除 {} 失败：{e}", path.display()))?;
            }
        }
        Ok(state())
    }
}

fn build(enabled: bool, detail: Option<String>) -> AutostartState {
    AutostartState {
        enabled,
        task: TASK.to_string(),
        mechanism: imp::mechanism().to_string(),
        detail,
    }
}

pub fn state() -> AutostartState {
    imp::state()
}

pub fn set(enabled: bool) -> Result<AutostartState, String> {
    imp::set(enabled)
}
