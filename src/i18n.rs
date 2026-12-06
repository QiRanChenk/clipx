//! Minimal two-language support. Every user-facing string is written inline
//! as `tr!("中文", "English")`, so there is no key table to keep in sync.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_english(en: bool) {
    ENGLISH.store(en, Ordering::Relaxed);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Detect the OS UI language. Anything that is not Chinese falls back to English.
pub fn system_is_chinese() -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::platform::preferred_language()
            .map(|l| l.starts_with("zh"))
            .unwrap_or(true)
    }
    #[cfg(windows)]
    {
        crate::platform::preferred_language()
            .map(|l| l.starts_with("zh"))
            .unwrap_or(true)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        std::env::var("LANG").map(|l| l.starts_with("zh")).unwrap_or(true)
    }
}

#[macro_export]
macro_rules! tr {
    ($zh:expr, $en:expr) => {
        if $crate::i18n::is_english() { $en } else { $zh }
    };
}

/// Human readable relative time.
pub fn relative_time(ts_ms: i64) -> String {
    let now = chrono::Local::now().timestamp_millis();
    let diff = (now - ts_ms).max(0) / 1000;
    let en = is_english();
    if diff < 45 {
        return if en { "just now".into() } else { "刚刚".into() };
    }
    if diff < 3600 {
        let m = (diff / 60).max(1);
        return if en { format!("{m} min ago") } else { format!("{m} 分钟前") };
    }
    let dt = chrono::DateTime::from_timestamp_millis(ts_ms)
        .map(|d| d.with_timezone(&chrono::Local))
        .unwrap_or_else(chrono::Local::now);
    let today = chrono::Local::now().date_naive();
    let days = (today - dt.date_naive()).num_days();
    if days == 0 {
        let h = diff / 3600;
        return if en { format!("{h} h ago") } else { format!("{h} 小时前") };
    }
    if days == 1 {
        return if en { format!("Yesterday {}", dt.format("%H:%M")) } else { format!("昨天 {}", dt.format("%H:%M")) };
    }
    if days < 7 {
        return if en { format!("{days} days ago") } else { format!("{days} 天前") };
    }
    if dt.date_naive().format("%Y").to_string() == today.format("%Y").to_string() {
        return dt.format("%m-%d %H:%M").to_string();
    }
    dt.format("%Y-%m-%d").to_string()
}

pub fn full_time(ts_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ts_ms)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

pub fn human_bytes(n: i64) -> String {
    let n = n as f64;
    if n < 1024.0 {
        format!("{} B", n as i64)
    } else if n < 1024.0 * 1024.0 {
        format!("{:.1} KB", n / 1024.0)
    } else if n < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} MB", n / 1024.0 / 1024.0)
    } else {
        format!("{:.2} GB", n / 1024.0 / 1024.0 / 1024.0)
    }
}

/// Group label for the history list.
pub fn day_bucket(ts_ms: i64) -> u8 {
    let dt = chrono::DateTime::from_timestamp_millis(ts_ms)
        .map(|d| d.with_timezone(&chrono::Local).date_naive())
        .unwrap_or_else(|| chrono::Local::now().date_naive());
    let days = (chrono::Local::now().date_naive() - dt).num_days();
    match days {
        i64::MIN..=0 => 0,
        1 => 1,
        2..=6 => 2,
        _ => 3,
    }
}

pub fn bucket_label(b: u8) -> &'static str {
    match b {
        0 => tr!("今天", "Today"),
        1 => tr!("昨天", "Yesterday"),
        2 => tr!("近 7 天", "Last 7 days"),
        _ => tr!("更早", "Earlier"),
    }
}
