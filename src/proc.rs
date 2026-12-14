use std::process::Command;

/// Windows：隐藏子进程控制台窗口。GUI 程序启动 curl/cmd 时，
/// 默认会新建控制台窗口一闪而过；CREATE_NO_WINDOW 可以消除它。
pub fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}
