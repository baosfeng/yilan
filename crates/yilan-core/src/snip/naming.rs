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

/// 默认命名模板：展开后与旧 `file_name` 逐字节一致。
pub const DEFAULT_TEMPLATE: &str = "Snipaste_{date}_{time}";
/// 模板展开后的文件名主干长度上限（Unicode 字符数）。
pub const MAX_STEM_CHARS: usize = 120;

/// 原始展开（未清洗）：只替换已知占位符，`{seq}` 首次为空串、冲突起 `_2`。
pub fn expand_template(template: &str, ms: i64, seq: u32) -> String {
    let local = local_datetime(ms);
    let date = format!(
        "{:04}-{:02}-{:02}",
        local.year(),
        u8::from(local.month()),
        local.day()
    );
    let time = format!(
        "{:02}-{:02}-{:02}",
        local.hour(),
        local.minute(),
        local.second()
    );
    let datetime = format!("{date}_{time}");
    let timestamp = ms.div_euclid(1000).to_string();
    let sequence = if seq <= 1 {
        String::new()
    } else {
        format!("_{seq}")
    };
    template
        .replace("{datetime}", &datetime)
        .replace("{date}", &date)
        .replace("{time}", &time)
        .replace("{timestamp}", &timestamp)
        .replace("{seq}", &sequence)
        .replace("{year}", &format!("{:04}", local.year()))
        .replace("{month}", &format!("{:02}", u8::from(local.month())))
        .replace("{day}", &format!("{:02}", local.day()))
        .replace("{hour}", &format!("{:02}", local.hour()))
        .replace("{minute}", &format!("{:02}", local.minute()))
        .replace("{second}", &format!("{:02}", local.second()))
}

/// 非法字符清洗：路径分隔符 / 文件名保留字符 / 控制字符 → `_`；去首尾空白与尾部点；限长。
pub fn sanitize_stem(raw: &str) -> String {
    let replaced: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = replaced.trim();
    let truncated: String = trimmed.chars().take(MAX_STEM_CHARS).collect();
    truncated.trim_end_matches(['.', ' ']).trim().to_string()
}

/// 模板 → 主干（空则回退默认模板）；`seq` 语义同 [`expand_template`]。
pub fn template_stem(template: &str, ms: i64, seq: u32) -> String {
    let expanded = expand_template(template, ms, seq);
    let stem = sanitize_stem(&expanded);
    if stem.is_empty() {
        sanitize_stem(&expand_template(DEFAULT_TEMPLATE, ms, seq))
    } else {
        stem
    }
}

/// 模板 → 完整文件名（主干 + 格式扩展名）。
pub fn template_file_name(template: &str, ms: i64, format: SnipFormat, seq: u32) -> String {
    format!(
        "{}.{}",
        template_stem(template, ms, seq),
        format.extension()
    )
}

/// 模板命名 + 冲突处理：含 `{seq}` 时用序号展开，否则沿用 `_2` 追加规则。
pub fn unique_template_name(
    template: &str,
    ms: i64,
    format: SnipFormat,
    exists: impl Fn(&str) -> bool,
) -> String {
    if template.contains("{seq}") {
        let mut seq: u32 = 1;
        loop {
            let candidate = template_file_name(template, ms, format, seq);
            if !exists(&candidate) {
                return candidate;
            }
            seq = seq.saturating_add(1);
            if seq == u32::MAX {
                return candidate;
            }
        }
    }
    let base = template_file_name(template, ms, format, 1);
    unique_file_name_with(&base, exists)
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

    #[test]
    fn default_template_expands_to_legacy_name() {
        let legacy = file_name(SAMPLE_MS, SnipFormat::Png);
        let templated = template_file_name(DEFAULT_TEMPLATE, SAMPLE_MS, SnipFormat::Png, 1);
        assert_eq!(templated, legacy);
        assert_eq!(templated, "Snipaste_2024-01-02_03-04-05.png");
        assert_eq!(
            expand_template(DEFAULT_TEMPLATE, SAMPLE_MS, 1),
            "Snipaste_2024-01-02_03-04-05"
        );
        assert_eq!(
            template_file_name(DEFAULT_TEMPLATE, SAMPLE_MS, SnipFormat::Jpeg, 1),
            "Snipaste_2024-01-02_03-04-05.jpg"
        );
    }

    #[test]
    fn template_placeholders_expand() {
        assert_eq!(expand_template("{date}", SAMPLE_MS, 1), "2024-01-02");
        assert_eq!(expand_template("{time}", SAMPLE_MS, 1), "03-04-05");
        assert_eq!(
            expand_template("{datetime}", SAMPLE_MS, 1),
            "2024-01-02_03-04-05"
        );
        assert_eq!(expand_template("{timestamp}", SAMPLE_MS, 1), "1704135845");
        assert_eq!(
            expand_template(
                "{year}-{month}-{day} {hour}.{minute}.{second}",
                SAMPLE_MS,
                1
            ),
            "2024-01-02 03.04.05"
        );
        // 未知占位符原样保留；{seq} 首次为空、冲突起 _2。
        assert_eq!(expand_template("shot_{foo}", SAMPLE_MS, 1), "shot_{foo}");
        assert_eq!(expand_template("shot{seq}", SAMPLE_MS, 1), "shot");
        assert_eq!(expand_template("shot{seq}", SAMPLE_MS, 2), "shot_2");
    }

    #[test]
    fn template_sanitizes_illegal_characters_and_length() {
        assert_eq!(
            sanitize_stem("a/b\\c:d*e?f\"g<h>i|j\u{7}"),
            "a_b_c_d_e_f_g_h_i_j_"
        );
        assert_eq!(sanitize_stem("  hello..  "), "hello");
        assert_eq!(sanitize_stem("   "), "");
        let long = "x".repeat(200);
        assert_eq!(sanitize_stem(&long).chars().count(), MAX_STEM_CHARS);
        // 清洗后为空回退默认模板
        assert_eq!(
            template_stem("", SAMPLE_MS, 1),
            "Snipaste_2024-01-02_03-04-05"
        );
        assert_eq!(
            template_file_name("...", SAMPLE_MS, SnipFormat::Png, 1),
            "Snipaste_2024-01-02_03-04-05.png"
        );
    }

    #[test]
    fn template_collision_keeps_sequence_logic() {
        // 不含 {seq}：沿用 _2/_3 追加
        let first = template_file_name("{date} {time}", SAMPLE_MS, SnipFormat::Png, 1);
        let taken = [first.clone()];
        let chosen = unique_template_name("{date} {time}", SAMPLE_MS, SnipFormat::Png, |n| {
            taken.iter().any(|t| t == n)
        });
        assert_eq!(chosen, "2024-01-02 03-04-05_2.png");
        // 含 {seq}：序号直接替换占位符，首次无后缀
        let chosen = unique_template_name("shot{seq}", SAMPLE_MS, SnipFormat::Png, |n| {
            n == "shot.png" || n == "shot_2.png"
        });
        assert_eq!(chosen, "shot_3.png");
    }
}
