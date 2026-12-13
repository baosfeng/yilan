//! 文本规范化、SHA-256 与 UTF-8 安全截断。

use sha2::{Digest, Sha256};

use crate::clipboard::limits;

/// 换行统一为 LF（CRLF / CR → LF）。
pub fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// 对字节取 SHA-256，输出 64 位小写十六进制。
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let bytes: &[u8] = digest.as_ref();
    let mut out = String::with_capacity(64);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// 按 UTF-8 字符边界截断；返回 (截断后文本, 是否截断)。
pub fn truncate_utf8(text: &str, max_bytes: usize) -> (&str, bool) {
    if text.len() <= max_bytes {
        return (text, false);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], true)
}

/// 落库前的正文规范化：换行统一 + 上限截断（不丢整条）。
pub fn normalize_text(text: &str, max_bytes: usize) -> (String, bool) {
    let normalized = normalize_newlines(text);
    let (cut, truncated) = truncate_utf8(&normalized, max_bytes);
    if truncated {
        (cut.to_string(), true)
    } else {
        (normalized, false)
    }
}

/// 卡片摘要：取前 200 个字符，换行 / 制表转空格。
pub fn preview_text(text: &str) -> String {
    let flattened: String = text
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .take(limits::PREVIEW_CHARS)
        .collect();
    flattened.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sha256_hex(b"abc").len(), 64);
    }

    #[test]
    fn newlines_are_normalized() {
        assert_eq!(normalize_newlines("a\r\nb\rc\n"), "a\nb\nc\n");
        assert_eq!(normalize_newlines("无换行"), "无换行");
    }

    #[test]
    fn truncation_stays_on_char_boundary_and_flags() {
        // 「测」占 3 字节，上限 4 只能保留一个完整字符。
        let (cut, truncated) = truncate_utf8("测试", 4);
        assert_eq!(cut, "测");
        assert!(truncated);
        assert_eq!(truncate_utf8("abc", 3), ("abc", false));
        assert_eq!(truncate_utf8("abc", 0), ("", true));
    }

    #[test]
    fn normalize_text_truncates_without_dropping_item() {
        let long = "a".repeat(limits::TEXT_MAX_BYTES + 8);
        let (text, truncated) = normalize_text(&long, limits::TEXT_MAX_BYTES);
        assert_eq!(text.len(), limits::TEXT_MAX_BYTES);
        assert!(truncated);

        let (same, truncated) = normalize_text("x\r\ny", limits::TEXT_MAX_BYTES);
        assert_eq!(same, "x\ny");
        assert!(!truncated);
    }

    #[test]
    fn preview_is_single_line_and_capped() {
        assert_eq!(preview_text("  a\nb  "), "  a b");
        assert_eq!(preview_text(&"字".repeat(300)).chars().count(), 200);
    }
}
