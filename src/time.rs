use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn file_ms(time: std::io::Result<SystemTime>) -> i64 {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 解析 ISO-8601 时间戳（`2026-12-01T02:49:03.058Z`、`...+08:00`）为 epoch 毫秒。
/// 标准库没有日历换算，这里用 days_from_civil 算法手算，避免为格式化引入 chrono。
pub fn iso_to_ms(raw: &str) -> Option<i64> {
    let s = raw.trim();
    let bytes = s.as_bytes();
    if bytes.len() < 20 {
        return None;
    }
    let num = |from: usize, to: usize| -> Option<i64> {
        let part = s.get(from..to)?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse::<i64>().ok()
    };

    let year = num(0, 4)?;
    let month = num(5, 7)?;
    let day = num(8, 10)?;
    let hour = num(11, 13)?;
    let minute = num(14, 16)?;
    let second = num(17, 19)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60
    {
        return None;
    }

    let mut idx = 19;
    let mut millis = 0i64;
    if bytes.get(idx) == Some(&b'.') {
        let start = idx + 1;
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let frac = s.get(start..end)?;
        let take = frac.len().min(3);
        millis = frac.get(..take)?.parse::<i64>().ok()?;
        for _ in take..3 {
            millis *= 10;
        }
        idx = end;
    }

    let mut offset_minutes = 0i64;
    match bytes.get(idx) {
        Some(b'Z') | Some(b'z') | None => {}
        Some(b'+') | Some(b'-') => {
            let sign = if bytes[idx] == b'+' { 1 } else { -1 };
            let hh = num(idx + 1, idx + 3)?;
            let mm = num(idx + 4, idx + 6)?;
            offset_minutes = sign * (hh * 60 + mm);
        }
        _ => return None,
    }

    let days = days_from_civil(year, month, day);
    Some(
        days * 86_400_000 + hour * 3_600_000 + minute * 60_000 + second * 1000 + millis
            - offset_minutes * 60_000,
    )
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_utc_with_millis() {
        assert_eq!(iso_to_ms("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(iso_to_ms("2026-12-01T02:49:03.058Z"), Some(1796093343058));
    }

    #[test]
    fn parses_with_offset() {
        assert_eq!(
            iso_to_ms("2026-12-01T10:49:03+08:00"),
            iso_to_ms("2026-12-01T02:49:03Z")
        );
        assert_eq!(iso_to_ms("1970-01-01T08:00:00+08:00"), Some(0));
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(iso_to_ms(""), None);
        assert_eq!(iso_to_ms("not-a-timestamp"), None);
        assert_eq!(iso_to_ms("2026-13-01T02:49:03Z"), None);
        assert_eq!(iso_to_ms("2026-12-01T25:49:03Z"), None);
    }
}
