//! 保存命名：Snipaste_yyyy-MM-dd_HH-mm-ss.png，同秒重名加序号；时区 Asia/Shanghai。
//!
//! 扩展名随格式（png / jpg）；同秒重名依次追加 _2、_3…

use time::{OffsetDateTime, UtcOffset};

use crate::snip::format::SnipFormat;

pub const FILE_PREFIX: &str = "Snipaste";
/// 中国标准时间固定 UTC+8，无夏令时。
pub const TZ_OFFSET_SECS: i32 = 8 * 3600;

fn local_datetime(ms: i64) -> OffsetDateTime {
    let offset = UtcOffset::from_whole_seconds(TZ_OFFSET_SECS).unwrap_or(UtcOffset::UTC);
    let seconds = ms.div_euclid(1000);
    match OffsetDateTime::from_unix_timestamp(seconds) {
        Ok(instant) => instant.to_offset(offset),
        Err(_) => OffsetDateTime::UNIX_EPOCH.to_offset(offset),
    }
}

/// 本地时间戳：yyyy-MM-dd_HH-mm-ss。
pub fn timestamp(ms: i64) -> String {
    let local = local_datetime(ms);
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    )
}

/// 完整文件名：Snipaste_2024-01-02_03-04-05.png。
pub fn file_name(ms: i64, format: SnipFormat) -> String {
    format!("{FILE_PREFIX}_{}.{}", timestamp(ms), format.extension())
}

/// 同秒重名时加序号：base → base_2 → base_3 …
pub fn unique_file_name_with(base: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(base) {
        return base.to_string();
    }
    let (stem, extension) = split_extension(base);
    let mut index: u32 = 2;
    loop {
        let candidate = match extension {
            Some(ext) => format!("{stem}_{index}.{ext}"),
            None => format!("{stem}_{index}"),
        };
        if !exists(&candidate) {
            return candidate;
        }
        index = index.saturating_add(1);
    }
}

/// 在已占用文件名集合里找下一个可用名。
pub fn unique_file_name(base: &str, taken: &[String]) -> String {
    unique_file_name_with(base, |name| taken.iter().any(|item| item == name))
}

fn split_extension(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => (stem, Some(ext)),
        _ => (name, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2024-01-02T03:04:05+08:00
    const SAMPLE_MS: i64 = 1_704_135_845_000;

    #[test]
    fn timestamp_uses_shanghai_offset() {
        assert_eq!(timestamp(SAMPLE_MS), "2024-01-02_03-04-05");
        assert_eq!(timestamp(0), "1970-01-01_08-00-00");
        // UTC 16:00 = 次日 00:00（+08），跨天必须按本地日
        assert_eq!(timestamp(1_704_124_800_000), "2024-01-02_00-00-00");
    }

    #[test]
    fn file_name_extension_follows_format() {
        assert_eq!(
            file_name(SAMPLE_MS, SnipFormat::Png),
            "Snipaste_2024-01-02_03-04-05.png"
        );
        assert_eq!(
            file_name(SAMPLE_MS, SnipFormat::Jpeg),
            "Snipaste_2024-01-02_03-04-05.jpg"
        );
    }

    #[test]
    fn same_second_collision_appends_sequence() {
        let base = file_name(SAMPLE_MS, SnipFormat::Png);
        assert_eq!(unique_file_name(&base, &[]), base);
        assert_eq!(
            unique_file_name(&base, std::slice::from_ref(&base)),
            "Snipaste_2024-01-02_03-04-05_2.png"
        );
        let taken = [
            base.clone(),
            "Snipaste_2024-01-02_03-04-05_2.png".to_string(),
        ];
        assert_eq!(
            unique_file_name(&base, &taken),
            "Snipaste_2024-01-02_03-04-05_3.png"
        );
    }

    #[test]
    fn unique_name_handles_missing_extension() {
        let taken = vec!["shot".to_string()];
        assert_eq!(unique_file_name("shot", &taken), "shot_2");
        // 隐藏文件名 .hidden 不被拆成 stem/ext
        assert_eq!(unique_file_name(".hidden", &[]), ".hidden");
    }

    #[test]
    fn unique_name_uses_existence_predicate() {
        let taken = ["a.png".to_string(), "a_2.png".to_string()];
        let chosen = unique_file_name_with("a.png", |name| taken.iter().any(|t| t == name));
        assert_eq!(chosen, "a_3.png");
    }
}
