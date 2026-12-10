use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OpenFlags};

use crate::adapters::SourceScan;
use crate::model::{SessionRecord, SourceSummary};

/// opencode、mimocode、kilo 共用同一套 schema（session / message / part），
/// 所以三者只需要这一个适配器，差异全部由数据库路径决定。
pub fn scan(id: &str, label: &str, db: &Path) -> SourceScan {
    let started = Instant::now();
    let root = db.to_string_lossy().to_string();
    if !db.exists() {
        return SourceScan::missing(id, label, "sqlite", &root, "未找到数据库");
    }

    let mut summary = SourceSummary::new(id, label, "sqlite", &root);
    summary.db_bytes = footprint(db);

    let mut sessions = Vec::new();
    match read_sessions(id, db, &root, &mut sessions) {
        Ok(()) => {
            summary.status = if sessions.is_empty() { "empty" } else { "ok" }.to_string();
            allocate_store_bytes(&mut sessions, summary.db_bytes);
        }
        Err(err) => {
            summary.status = "error".to_string();
            summary.note = Some(err);
        }
    }

    summary.elapsed_ms = started.elapsed().as_millis() as u64;
    SourceScan { summary, sessions }.finish()
}

fn read_sessions(
    source: &str,
    db: &Path,
    locator: &str,
    out: &mut Vec<SessionRecord>,
) -> Result<(), String> {
    let conn = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("打开数据库失败：{e}"))?;
    let _ = conn.busy_timeout(Duration::from_millis(2000));

    if !has_tables(&conn)? {
        return Err("缺少 session/message/part 表，可能不是 opencode 系数据库".to_string());
    }

    let mut index: HashMap<String, usize> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "select id, coalesce(title,''), directory, time_created, time_updated, \
                 time_archived, parent_id from session",
            )
            .map_err(|e| format!("读取 session 表失败：{e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    row.get::<_, Option<i64>>(4)?.unwrap_or(0),
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                ))
            })
            .map_err(|e| format!("执行 session 查询失败：{e}"))?;

        for row in rows {
            let (id, title, directory, created, updated, archived, parent) =
                row.map_err(|e| format!("解析 session 行失败：{e}"))?;
            let mut record = SessionRecord::new(id.clone(), source, locator);
            record.title = title;
            record.directory = directory;
            record.created_at = created;
            record.updated_at = updated;
            record.archived = archived.is_some();
            record.parent_id = parent;
            index.insert(id, out.len());
            out.push(record);
        }
    }

    aggregate_messages(&conn, out, &index)?;
    aggregate_parts(&conn, out, &index)?;
    Ok(())
}

fn has_tables(conn: &Connection) -> Result<bool, String> {
    let mut stmt = conn
        .prepare("select count(*) from sqlite_master where type='table' and name in ('session','message','part')")
        .map_err(|e| format!("读取表结构失败：{e}"))?;
    let count: i64 = stmt
        .query_row([], |row| row.get(0))
        .map_err(|e| format!("统计表结构失败：{e}"))?;
    Ok(count == 3)
}

fn aggregate_messages(
    conn: &Connection,
    out: &mut [SessionRecord],
    index: &HashMap<String, usize>,
) -> Result<(), String> {
    // length() 对 text 返回字符数，转 blob 后才是字节数，中文字符不会少算。
    let sql = "select session_id, count(*), \
               coalesce(sum(length(cast(data as blob))),0), \
               coalesce(sum(coalesce(iif(json_valid(data), json_extract(data,'$.tokens.input'), null),0) \
                          + coalesce(iif(json_valid(data), json_extract(data,'$.tokens.output'), null),0) \
                          + coalesce(iif(json_valid(data), json_extract(data,'$.tokens.reasoning'), null),0)),0), \
               group_concat(distinct iif(json_valid(data), json_extract(data,'$.modelID'), null)) \
               from message group by session_id";
    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("准备 message 聚合失败：{e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(|e| format!("执行 message 聚合失败：{e}"))?;

    for row in rows {
        let (session_id, messages, bytes, tokens, models) =
            row.map_err(|e| format!("解析 message 聚合失败：{e}"))?;
        let Some(&idx) = index.get(&session_id) else {
            continue;
        };
        let record = &mut out[idx];
        record.messages = messages.max(0) as u64;
        record.payload_bytes += bytes.max(0) as u64;
        record.tokens = if tokens > 0 { Some(tokens as u64) } else { None };
        if let Some(models) = models {
            record.models = models
                .split(',')
                .map(str::trim)
                .filter(|m| !m.is_empty() && *m != "null" && !m.starts_with('<'))
                .map(str::to_string)
                .collect();
        }
    }
    Ok(())
}

fn aggregate_parts(
    conn: &Connection,
    out: &mut [SessionRecord],
    index: &HashMap<String, usize>,
) -> Result<(), String> {
    {
        let mut stmt = conn
            .prepare(
                "select session_id, count(*), coalesce(sum(length(cast(data as blob))),0) \
                 from part group by session_id",
            )
            .map_err(|e| format!("准备 part 聚合失败：{e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| format!("执行 part 聚合失败：{e}"))?;
        for row in rows {
            let (session_id, parts, bytes) = row.map_err(|e| format!("解析 part 行失败：{e}"))?;
            if let Some(&idx) = index.get(&session_id) {
                out[idx].parts = parts.max(0) as u64;
                out[idx].payload_bytes += bytes.max(0) as u64;
            }
        }
    }

    {
        let mut stmt = conn
            .prepare(
                "select session_id, coalesce(iif(json_valid(data), json_extract(data,'$.type'), null),'unknown') as kind, \
                 coalesce(sum(length(cast(data as blob))),0) \
                 from part group by session_id, kind",
            )
            .map_err(|e| format!("准备类型分组失败：{e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| format!("执行类型分组失败：{e}"))?;
        for row in rows {
            let (session_id, kind, bytes) = row.map_err(|e| format!("解析类型分组失败：{e}"))?;
            let Some(&idx) = index.get(&session_id) else {
                continue;
            };
            let bytes = bytes.max(0) as u64;
            match kind.as_str() {
                "tool" => out[idx].breakdown.tool += bytes,
                "text" => out[idx].breakdown.text += bytes,
                "reasoning" => out[idx].breakdown.reasoning += bytes,
                "file" => out[idx].breakdown.file += bytes,
                _ => out[idx].breakdown.other += bytes,
            }
        }
    }
    Ok(())
}

/// SQLite 库被所有会话共享，单会话的落盘占用无法直接读出，
/// 这里按会话正文占比分摊整库大小，差余全部计入最大的那个会话，保证合计等于整库。
fn allocate_store_bytes(sessions: &mut [SessionRecord], db_bytes: u64) {
    let total: u128 = sessions.iter().map(|s| s.payload_bytes as u128).sum();
    if total == 0 || db_bytes == 0 {
        return;
    }
    let mut assigned: u64 = 0;
    for session in sessions.iter_mut() {
        let share = (db_bytes as u128 * session.payload_bytes as u128 / total) as u64;
        session.store_bytes = share;
        assigned += share;
    }
    if let Some(largest) = sessions.iter_mut().max_by_key(|s| s.payload_bytes) {
        largest.store_bytes += db_bytes.saturating_sub(assigned);
    }
}

fn footprint(db: &Path) -> u64 {
    let mut total = std::fs::metadata(db).map(|m| m.len()).unwrap_or(0);
    for suffix in ["-wal", "-shm"] {
        let mut path = db.as_os_str().to_os_string();
        path.push(suffix);
        total += std::fs::metadata(Path::new(&path))
            .map(|m| m.len())
            .unwrap_or(0);
    }
    total
}

