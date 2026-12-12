use std::env;
#[cfg(unix)]
use std::fs;

/// 设备的稳定名字：优先用显式配置，其次读 /etc/hostname 或 Windows 计算机名，
/// 最后退回 HOSTNAME 环境变量。小写化以便服务端按名字去重。
pub fn local_name() -> String {
    if let Ok(name) = env::var("ASL_DEVICE") {
        if !name.trim().is_empty() {
            return name.trim().to_lowercase();
        }
    }
    #[cfg(unix)]
    if let Ok(text) = fs::read_to_string("/etc/hostname") {
        let name = text.trim();
        if !name.is_empty() {
            return name.to_lowercase();
        }
    }
    #[cfg(windows)]
    if let Ok(name) = env::var("COMPUTERNAME") {
        if !name.is_empty() {
            return name.to_lowercase();
        }
    }
    // Windows 上 COMPUTERNAME 通常可用；再兜底 HOSTNAME / USERNAME
    env::var("HOSTNAME")
        .or_else(|_| env::var("COMPUTERNAME"))
        .or_else(|_| env::var("USERNAME"))
        .unwrap_or_else(|_| "local".to_string())
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_name_is_lowercase_and_nonempty() {
        let name = local_name();
        assert!(!name.is_empty());
        assert_eq!(name, name.to_lowercase());
    }
}
