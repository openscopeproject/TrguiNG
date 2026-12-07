//! Human readable value formatting, mirroring `src/trutil.ts`.

const SI_UNITS: [&str; 8] = ["B", "KB", "MB", "GB", "TB", "PB", "EB", "ZB"];

pub fn bytes_to_human_readable_str(value: u64, max_precision: u32) -> String {
    let value = value as f64;
    let mut unit_idx = 0usize;
    let mut divisor = 1.0f64;
    while unit_idx + 1 < SI_UNITS.len() && value >= 1024.0 * divisor {
        unit_idx += 1;
        divisor *= 1024.0;
    }
    let tmp = value / divisor;
    let mut precision = max_precision as i32;
    if tmp >= 100.0 {
        precision -= 1;
    }
    if unit_idx == 0 {
        precision = 0;
    }
    if precision < 0 {
        precision = 0;
    }
    let prec = precision.max(0) as usize;
    format!("{tmp:.prec$} {}", SI_UNITS[unit_idx])
}

pub fn byte_rate_to_human_readable_str(value_bytes: i64) -> String {
    if value_bytes < 0 {
        "\u{221e}".to_string()
    } else {
        format!("{}/s", bytes_to_human_readable_str(value_bytes as u64, 2))
    }
}

/// Coarse duration like `secondsToHumanReadableStr` in trutil.ts.
pub fn seconds_to_human_readable_str(value: i64) -> String {
    if value <= 0 {
        return String::new();
    }
    let days = value / 86400;
    let mut hours = (value / 3600) % 24;
    let mut minutes = (value / 60) % 60;
    let mut seconds = value % 60;
    if days >= 10 {
        hours = 0;
        minutes = 0;
        seconds = 0;
    } else if days > 0 {
        minutes = 0;
        seconds = 0;
    } else if hours > 0 {
        seconds = 0;
    }
    let mut parts: Vec<String> = Vec::new();
    if days > 0 {
        parts.push(format!("{days}d"));
    }
    if hours > 0 {
        parts.push(format!("{hours}hr"));
    }
    if minutes > 0 {
        parts.push(format!("{minutes}min"));
    }
    if seconds > 0 {
        parts.push(format!("{seconds}s"));
    }
    parts.join(" ")
}

/// Days since epoch (1970-01-01) to civil date. Howard Hinnant's algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Unix timestamp to a date string; 0 means "never" and renders as "-".
pub fn timestamp_to_date_string(value: i64) -> String {
    if value == 0 {
        return "-".to_string();
    }
    let days = value.div_euclid(86400);
    let secs = value.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

pub fn ensure_path_delimiter(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let delimiter = if path.contains('\\') { '\\' } else { '/' };
    if path.chars().last() == Some(delimiter) {
        path.to_string()
    } else {
        format!("{path}{delimiter}")
    }
}

/// Mirrors `fileSystemSafeName` in trutil.ts.
pub fn file_system_safe_name(name: &str) -> String {
    if name.is_empty() {
        return "_".to_string();
    }
    name.chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '\\' | '/' | '|' | '?' | '*') { '_' } else { c })
        .collect()
}

/// Current Unix time in seconds. `SystemTime::now()` panics on
/// wasm32-unknown-unknown, so the web build reads the JS clock instead.
#[cfg(target_arch = "wasm32")]
pub fn now_epoch_secs() -> i64 {
    (js_sys::Date::now() / 1000.0) as i64
}

#[cfg(not(target_arch = "wasm32"))]
pub fn now_epoch_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Current Unix time in milliseconds; same wasm split as `now_epoch_secs`.
#[cfg(target_arch = "wasm32")]
pub fn now_epoch_millis() -> u64 {
    js_sys::Date::now() as u64
}

#[cfg(not(target_arch = "wasm32"))]
pub fn now_epoch_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}