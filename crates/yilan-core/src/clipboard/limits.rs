//! 剪贴板容量、查询与采集上限常量。

pub const TEXT_MAX_BYTES: usize = 1024 * 1024;
/// 单份富格式（RTF / HTML）原文上限：超了只留纯文本并记 `rtf_dropped`。
pub const RICH_MAX_BYTES: usize = 1024 * 1024;
pub const IMAGE_MAX_BYTES: usize = 20 * 1024 * 1024;
pub const IMAGE_MAX_PIXELS: u64 = 64_000_000;
pub const IMAGE_MAX_SIDE: u32 = 32_768;
pub const PREVIEW_CHARS: usize = 200;
pub const MAX_FILE_PATHS: usize = 100;
pub const THUMB_MAX_SIDE: u32 = 320;

pub const LIST_DEFAULT: i64 = 200;
pub const LIST_MAX: i64 = 500;
pub const SEARCH_MAX: i64 = 100;
pub const SEARCH_CANDIDATES: i64 = 500;

pub const DEFAULT_MAX_ITEMS: i64 = 500;
pub const DEFAULT_RETENTION_DAYS: i64 = 30;
pub const DEFAULT_MAX_BYTES: i64 = 100 * 1024 * 1024;

/// 列表条数：≤0 返回空，超过上限截到 500。
pub fn clamp_list_limit(limit: Option<i64>) -> i64 {
    match limit {
        None => LIST_DEFAULT,
        Some(value) if value <= 0 => 0,
        Some(value) => value.min(LIST_MAX),
    }
}

/// 搜索条数：默认 100，≤0 返回空，上限 100。
pub fn clamp_search_limit(limit: Option<i64>) -> i64 {
    match limit {
        None => SEARCH_MAX,
        Some(value) if value <= 0 => 0,
        Some(value) => value.min(SEARCH_MAX),
    }
}

/// 偏移量：负数归一为 0。
pub fn clamp_offset(offset: Option<i64>) -> i64 {
    offset.unwrap_or(0).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_limits_are_clamped() {
        assert_eq!(clamp_list_limit(None), 200);
        assert_eq!(clamp_list_limit(Some(0)), 0);
        assert_eq!(clamp_list_limit(Some(-3)), 0);
        assert_eq!(clamp_list_limit(Some(9999)), 500);
        assert_eq!(clamp_search_limit(None), 100);
        assert_eq!(clamp_search_limit(Some(1000)), 100);
        assert_eq!(clamp_offset(Some(-5)), 0);
        assert_eq!(clamp_offset(None), 0);
    }
}
