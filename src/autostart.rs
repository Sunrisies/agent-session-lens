use std::process::Command;

use crate::model::AutostartState;

/// 注册表 Run 键下的值名。用 HKCU 而不用计划任务：本机普通权限下
/// `schtasks /Create` 会被拒绝（Access is denied），而 HKCU 写入始终允许。
pub const TASK: &str = "AgentSessionLens";
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

pub fn state() -> AutostartState {
    let enabled = Command::new("reg")
        .args(["query", RUN_KEY, "/v", TASK])
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);
    AutostartState {
        enabled,
        task: TASK.to_string(),
        detail: None,
    }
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
        // detail 只用于失败原因，成功时留空，避免调用方把它当成错误提示。
        return Ok(current);
    }

    Err(format!(
        "写入注册表失败（退出码 {}），请确认当前用户有 HKCU 写权限",
        output.status.code().unwrap_or(-1)
    ))
}
