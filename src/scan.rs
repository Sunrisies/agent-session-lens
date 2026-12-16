use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use crate::adapters::{self, SourceScan};
use crate::cache::{Cache, CachedSource, CachedWorkspace};
use crate::model::{SessionRecord, State, Totals};
use crate::paths;
use crate::time::{file_ms, now_ms};

const WORKSPACE_TTL_MS: i64 = 6 * 60 * 60 * 1000;
/// 未统计成功（目录不存在 / 无权限 / 文件太多）的结果不能缓存太久，
/// 否则可读的目录会因为一次失败长期显示成"未统计"。
const WORKSPACE_RETRY_MS: i64 = 30 * 60 * 1000;
const MAX_FILES_PER_WORKSPACE: u64 = 1_500_000;
const MAX_DEPTH: u8 = 40;

/// 粗粒度扫描进度：只需让用户知道当前扫到哪一步，不追求精确百分比。
#[derive(Clone, serde::Serialize)]
pub struct Progress {
    pub percent: u8,
    pub stage: String,
}

const TOTAL_STAGES: usize = 11; // 10 个数据源 + 工作区体积

pub fn publish_progress(published: &Mutex<Option<Progress>>, index: usize, stage: impl Into<String>) {
    let percent = (index * 100 / TOTAL_STAGES).min(100) as u8;
    *published.lock().unwrap_or_else(|e| e.into_inner()) = Some(Progress {
        percent,
        stage: stage.into(),
    });
}

pub fn scan_all(cache: &mut Cache) -> State {
    scan_all_with(cache, &Mutex::new(None))
}

pub fn scan_all_with(cache: &mut Cache, progress: &Mutex<Option<Progress>>) -> State {
    let started = Instant::now();
    let mut scans: Vec<SourceScan> = Vec::new();

    for (id, label, db) in paths::sqlite_sources() {
    publish_progress(progress, scans.len() + 1, format!("扫描 {label}"));
        let fingerprint = sqlite_fingerprint(&db);
        scans.push(cached_or_scan(cache, id, &fingerprint, || {
            adapters::opencode::scan(id, label, &db)
        }));
    }

    let codex_root = paths::codex_root();
    publish_progress(progress, scans.len() + 1, "扫描 Codex rollout");
    scans.push(cached_or_scan(
        cache,
        "codex",
        &dir_fingerprint(&codex_root),
        || adapters::codex::scan(&codex_root),
    ));

    let gemini_root = paths::gemini_root();
    publish_progress(progress, scans.len() + 1, "扫描 Gemini CLI");
    scans.push(cached_or_scan(
        cache,
        "gemini",
        &dir_fingerprint(&gemini_root),
        || adapters::gemini::scan(&gemini_root),
    ));

    let dsh_root = paths::dsh_root();
    publish_progress(progress, scans.len() + 1, "扫描 DeepSeek dsh");
    scans.push(cached_or_scan(
        cache,
        "dsh",
        &dir_fingerprint(&dsh_root),
        || adapters::dsh::scan(&dsh_root),
    ));

    let pi_root = paths::pi_root();
    publish_progress(progress, scans.len() + 1, "扫描 Pi");
    scans.push(cached_or_scan(
        cache,
        "pi",
        &dir_fingerprint(&pi_root),
        || adapters::pi::scan(&pi_root),
    ));

    let qoder_root = paths::qoder_root();
    publish_progress(progress, scans.len() + 1, "扫描 Qoder");
    scans.push(cached_or_scan(
        cache,
        "qoder",
        &dir_fingerprint(&qoder_root),
        || adapters::qoder::scan(&qoder_root),
    ));

    let cline_root = paths::cline_root();
    publish_progress(progress, scans.len() + 1, "扫描 Cline");
    scans.push(cached_or_scan(
        cache,
        "cline",
        &dir_fingerprint(&cline_root),
        || adapters::cline::scan(&cline_root),
    ));

    let claude_root = paths::claude_root();
    publish_progress(progress, scans.len() + 1, "扫描 Claude Code");
    scans.push(cached_or_scan(
        cache,
        "claude",
        &dir_fingerprint(&claude_root),
        || adapters::claude::scan(&claude_root),
    ));

    let mut sessions: Vec<SessionRecord> = Vec::new();
    for scan in &mut scans {
        sessions.append(&mut scan.sessions);
    }

    publish_progress(progress, 9, "开始统计工作区体积");
    let workspace_total = apply_workspaces(&mut sessions, cache, progress);

    publish_progress(progress, TOTAL_STAGES, "整理结果");
    let mut sources = Vec::with_capacity(scans.len());
    for scan in scans {
        let mut summary = scan.summary;
        let owned: Vec<&SessionRecord> = sessions
            .iter()
            .filter(|s| s.source == summary.id)
            .collect();
        summary.sessions = owned.len();
        summary.payload_bytes = owned.iter().map(|s| s.payload_bytes).sum();
        summary.workspace_bytes = owned.iter().map(|s| s.workspace_bytes).sum();
        sources.push(summary);
    }

    let totals = Totals {
        sessions: sessions.len(),
        payload_bytes: sessions.iter().map(|s| s.payload_bytes).sum(),
        store_bytes: sessions.iter().map(|s| s.store_bytes).sum(),
        workspace_bytes: workspace_total,
        // 用各源汇总值相加，而不是逐会话相加：Codex 的线程累计值已在源内去重。
        tokens: sources.iter().map(|s| s.tokens).sum(),
    };

    // 缓存里存的是工作区体积算完之后的记录，这样下次启动可以直接拿缓存渲染首屏。
    for summary in &sources {
        if let Some(entry) = cache.sources.get_mut(&summary.id) {
            entry.summary = summary.clone();
            entry.sessions = sessions
                .iter()
                .filter(|s| s.source == summary.id)
                .cloned()
                .collect();
        }
    }

    let mut warnings = Vec::new();
    for source in &sources {
        if source.status == "error" {
            warnings.push(format!(
                "{} 读取失败：{}",
                source.label,
                source.note.clone().unwrap_or_default()
            ));
        }
    }

    State {
        version: now_ms() as u64,
        scanning: false,
        scanned_at: now_ms(),
        duration_ms: started.elapsed().as_millis() as u64,
        totals,
        sources,
        devices: Vec::new(),
        sessions,
        warnings,
    }
}

/// 首屏用：不碰磁盘指标，只把上次扫描结果直接还原成 State，
/// 真实扫描在后台线程里进行，完成后由前端按 version 拉取新数据。
pub fn state_from_cache(cache: &Cache) -> State {
    let mut sources = Vec::new();
    let mut sessions: Vec<SessionRecord> = Vec::new();
    for entry in cache.sources.values() {
        sources.push(entry.summary.clone());
        sessions.extend(entry.sessions.iter().cloned());
    }
    sources.sort_by(|a, b| a.id.cmp(&b.id));

    let totals = Totals {
        sessions: sessions.len(),
        payload_bytes: sessions.iter().map(|s| s.payload_bytes).sum(),
        store_bytes: sessions.iter().map(|s| s.store_bytes).sum(),
        workspace_bytes: sessions.iter().map(|s| s.workspace_bytes).sum(),
        tokens: sources.iter().map(|s| s.tokens).sum(),
    };

    State {
        version: 0,
        scanning: true,
        scanned_at: 0,
        duration_ms: 0,
        totals,
        sources,
        devices: Vec::new(),
        sessions,
        warnings: Vec::new(),
    }
}

fn cached_or_scan(
    cache: &mut Cache,
    id: &str,
    fingerprint: &str,
    run: impl FnOnce() -> SourceScan,
) -> SourceScan {
    if let Some(entry) = cache.sources.get(id) {
        if entry.fingerprint == fingerprint {
            return SourceScan {
                summary: entry.summary.clone(),
                sessions: entry.sessions.clone(),
            };
        }
    }
    let scan = run();
    cache.sources.insert(
        id.to_string(),
        CachedSource {
            fingerprint: fingerprint.to_string(),
            summary: scan.summary.clone(),
            sessions: scan.sessions.clone(),
        },
    );
    scan
}

fn sqlite_fingerprint(db: &Path) -> String {
    let mut parts = Vec::new();
    for suffix in ["", "-wal"] {
        let mut path = db.as_os_str().to_os_string();
        path.push(suffix);
        let meta = std::fs::metadata(Path::new(&path));
        match meta {
            Ok(meta) => parts.push(format!("{}:{}", meta.len(), file_ms(meta.modified()))),
            Err(_) => parts.push("-".to_string()),
        }
    }
    parts.join("|")
}

fn dir_fingerprint(root: &Path) -> String {
    if !root.is_dir() {
        return "missing".to_string();
    }
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut newest = 0i64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file() {
                files += 1;
                if let Ok(meta) = entry.metadata() {
                    bytes += meta.len();
                    newest = newest.max(file_ms(meta.modified()));
                }
            }
        }
    }
    format!("{files}:{bytes}:{newest}")
}

fn normalize(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    if cfg!(windows) {
        trimmed.to_lowercase().replace('/', "\\")
    } else {
        trimmed.to_string()
    }
}

fn is_dangerous(key: &str) -> bool {
    let trimmed = key.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        return true;
    }
    // 用户主目录本身不能递归统计：里面有 Library/缓存/整个项目树，
    // 实测 macOS 上一个会话的 cwd 就是 $HOME，遍历会长时间卡住。
    // 路径比较统一走 normalize，Windows 大小写不敏感也能覆盖。
    let home = crate::paths::home();
    let home_key = normalize(&home.to_string_lossy());
    if !home_key.is_empty() && key == home_key {
        return true;
    }
    #[cfg(windows)]
    {
        let bytes = trimmed.as_bytes();
        return bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn apply_workspaces(sessions: &mut [SessionRecord], cache: &mut Cache, progress: &Mutex<Option<Progress>>) -> u64 {
    let now = now_ms();
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for idx in 0..sessions.len() {
        let Some(directory) = sessions[idx].directory.clone() else {
            // 没有记录工作区路径（Codex 缺 cwd、Gemini 缺 .project_root 等），
            // 没有可统计的对象，标成未统计而不是永远 pending。
            sessions[idx].workspace_state = "denied".to_string();
            sessions[idx].workspace_bytes = 0;
            continue;
        };
        let key = normalize(&directory);
        if key.is_empty() {
            // 归一化后为空的只有根目录（"/"、"\")，扫它等于扫整块盘。
            sessions[idx].workspace_state = "denied".to_string();
            sessions[idx].workspace_bytes = 0;
            continue;
        }
        groups.entry(key).or_default().push(idx);
    }

    let mut resolved: HashMap<String, (u64, String, i64)> = HashMap::new();
    let mut pending: Vec<(String, PathBuf)> = Vec::new();

    for (key, indices) in &groups {
        if is_dangerous(key) {
            // 有些会话的 directory 直接是盘符根目录（实测 mimocode 里有 59 个是 "/"），
            // 扫它会等于扫整块盘，必须挡掉。
            resolved.insert(key.clone(), (0, "denied".to_string(), now));
            continue;
        }
        let newest = indices
            .iter()
            .map(|&i| sessions[i].updated_at)
            .max()
            .unwrap_or(0);
        if let Some(hit) = cache.workspaces.get(key) {
            // 成功的测量有 6 小时有效期；失败的只压 30 分钟就去重试。
            let fresh = if hit.state == "measured" {
                now - hit.measured_at < WORKSPACE_TTL_MS && hit.measured_at >= newest
            } else {
                now - hit.measured_at < WORKSPACE_RETRY_MS
            };
            if fresh {
                resolved.insert(key.clone(), (hit.bytes, hit.state.clone(), hit.measured_at));
                continue;
            }
        }
        let Some(directory) = sessions[indices[0]].directory.clone() else {
            continue;
        };
        pending.push((key.clone(), PathBuf::from(directory)));
    }

    publish_progress(progress, 10, "统计工作区体积：准备目录列表");
    let measured: Mutex<Vec<(String, Option<u64>)>> = Mutex::new(Vec::new());
    if !pending.is_empty() {
        let queue = Mutex::new(pending.into_iter());
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 8);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    loop {
                        let next = {
                            let mut guard = queue.lock().unwrap();
                            guard.next()
                        };
                        let Some((key, path)) = next else { break };
                        let bytes = measure_dir(&path);
                        measured.lock().unwrap().push((key, bytes));
                    }
                });
            }
        });
    }

    publish_progress(progress, 11, "统计工作区体积：汇总中");
    for (key, bytes) in measured.into_inner().unwrap() {
        let (value, state) = match bytes {
            Some(bytes) => (bytes, "measured".to_string()),
            None => (0u64, "denied".to_string()),
        };
        resolved.insert(key.clone(), (value, state.clone(), now));
        cache.workspaces.insert(
            key,
            CachedWorkspace {
                bytes: value,
                measured_at: now,
                state,
            },
        );
    }

    let mut total = 0u64;
    for (key, indices) in groups {
        let (bytes, state, measured_at) = resolved
            .get(&key)
            .cloned()
            .unwrap_or((0, "pending".to_string(), 0));
        let mut ordered = indices;
        ordered.sort_by_key(|&i| std::cmp::Reverse(sessions[i].updated_at));
        for (rank, idx) in ordered.into_iter().enumerate() {
            if rank == 0 {
                sessions[idx].workspace_bytes = bytes;
                sessions[idx].workspace_state = state.clone();
                sessions[idx].workspace_measured_at = if measured_at > 0 { Some(measured_at) } else { None };
                total += bytes;
            } else {
                sessions[idx].workspace_bytes = 0;
                sessions[idx].workspace_state = "shared".to_string();
            }
        }
    }
    total
}

fn measure_dir(root: &Path) -> Option<u64> {
    let mut total = 0u64;
    let mut files = 0u64;
    let mut stack = vec![(root.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_DEPTH {
            continue;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            // 顶层目录读不了才算 denied；子目录读不了就跳过，不否定整体结果。
            Err(_) if depth == 0 => return None,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                stack.push((entry.path(), depth + 1));
            } else if file_type.is_file() {
                files += 1;
                if files > MAX_FILES_PER_WORKSPACE {
                    return None;
                }
                total += entry.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn flags_drive_roots_as_dangerous() {
        assert!(is_dangerous("c:"));
        assert!(is_dangerous("d:"));
        assert!(is_dangerous("\\"));
        assert!(is_dangerous(""));
        assert!(!is_dangerous("c"));
        assert!(!is_dangerous("d:\\project\\app"));
    }

    #[cfg(windows)]
    #[test]
    fn normalizes_windows_paths() {
        assert_eq!(normalize(" D:\\Project\\App\\ "), "d:\\project\\app");
        assert_eq!(normalize("D:/Project/App"), "d:\\project\\app");
    }

    #[cfg(not(windows))]
    #[test]
    fn keeps_unix_paths_case_sensitive() {
        assert_eq!(normalize("/home/u/Project/"), "/home/u/Project");
        assert_ne!(normalize("/home/u/Project"), normalize("/home/u/project"));
        assert!(is_dangerous("/"));
        assert!(!is_dangerous("/home/u/project"));
    }

    #[test]
    fn shares_workspace_bytes_across_sessions_of_same_dir() {
        let dir = std::env::temp_dir().join(format!("asl-ws-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.bin"), vec![0u8; 1024]).unwrap();

        let mut cache = Cache::default();
        let mut sessions = vec![
            make_session("newer", &dir, 2_000),
            make_session("older", &dir, 1_000),
        ];
        let total = apply_workspaces(&mut sessions, &mut cache, &Mutex::new(None));

        assert_eq!(total, 1024);
        assert_eq!(sessions[0].workspace_state, "measured");
        assert_eq!(sessions[0].workspace_bytes, 1024);
        assert_eq!(sessions[1].workspace_state, "shared");
        assert_eq!(sessions[1].workspace_bytes, 0);

        std::fs::remove_dir_all(&dir).ok();
    }

    fn make_session(id: &str, dir: &Path, updated: i64) -> SessionRecord {
        let mut session = SessionRecord::new(id.to_string(), "test", "test");
        session.directory = Some(dir.to_string_lossy().to_string());
        session.updated_at = updated;
        session
    }
    #[test]
    fn retries_denied_workspaces_after_the_short_window() {
        let dir = std::env::temp_dir().join(format!("asl-retry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.bin"), vec![0u8; 2048]).unwrap();

        let mut cache = Cache::default();
        cache.workspaces.insert(
            normalize(&dir.to_string_lossy()),
            CachedWorkspace {
                bytes: 0,
                measured_at: now_ms() - 31 * 60 * 1000,
                state: "denied".to_string(),
            },
        );

        let mut sessions = vec![make_session("s1", &dir, 0)];
        let total = apply_workspaces(&mut sessions, &mut cache, &Mutex::new(None));

        assert_eq!(total, 2048, "过期的 denied 应该被重新测量");
        assert_eq!(sessions[0].workspace_state, "measured");
        assert!(sessions[0].workspace_measured_at.is_some());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn reuses_recent_denied_workspaces() {
        let dir = std::env::temp_dir().join(format!("asl-noretry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.bin"), vec![0u8; 4096]).unwrap();

        let mut cache = Cache::default();
        cache.workspaces.insert(
            normalize(&dir.to_string_lossy()),
            CachedWorkspace {
                bytes: 0,
                measured_at: now_ms() - 5 * 60 * 1000,
                state: "denied".to_string(),
            },
        );

        let mut sessions = vec![make_session("s1", &dir, 0)];
        let total = apply_workspaces(&mut sessions, &mut cache, &Mutex::new(None));

        assert_eq!(total, 0, "刚失败过的目录不必每轮都重扫");
        assert_eq!(sessions[0].workspace_state, "denied");

        std::fs::remove_dir_all(&dir).ok();
    }
}
