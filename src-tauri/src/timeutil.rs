//! 时间工具：统一的日期 / 时间换算，不引入 chrono 依赖。
//! 核心算法是 Howard Hinnant 的 civil-from-days（天数 ↔ 年月日）。
//! 智能体提示词（日期注入）、工具执行器（createdAt）、
//! 服务端（备份时间戳）共用这一份实现，避免重复代码。

use std::time::{SystemTime, UNIX_EPOCH};

/// 当前 UTC 自 1970-01-01 的天数（日期换算的基准）
pub fn now_days() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
        / 86400
}

/// civil-from-days：天数 → (年, 月, 日)
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// 今天的日期字符串（YYYY-MM-DD），注入提示词供模型推断相对时间
pub fn today_string() -> String {
    let (y, m, d) = civil_from_days(now_days());
    format!("{y:04}-{m:02}-{d:02}")
}

/// 星期几的中文名（days 为自 1970-01-01 的天数；1970-01-01 是星期四）
pub fn weekday_string(days: i64) -> &'static str {
    const NAMES: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];
    let idx = (((days % 7) + 7) % 7 + 4) % 7;
    NAMES[idx as usize]
}

/// 当前 UTC 时间的 ISO 字符串（YYYY-MM-DDTHH:MM:SSZ），用作 createdAt 等时间戳
pub fn now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let tod = secs.rem_euclid(86400);
    let (h, mi, s) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    let (y, m, d) = civil_from_days(secs.div_euclid(86400));
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}
