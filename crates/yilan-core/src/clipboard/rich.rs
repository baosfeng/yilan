//! 富文本采集口径（M12.4）：同一条目保留纯文本 + RTF / HTML 原文。
//!
//! 只留「能按 UTF-8 解码、且单份不超阈值」的格式原文：
//! - 解不出来（非法字节）就丢弃，不写一个会毁掉粘贴的半截字符串；
//! - 单份超过 1 MiB 也只留纯文本，并置 `rtf_dropped` 让 UI 知道降级过。

use crate::clipboard::limits::RICH_MAX_BYTES;

/// 采集到的富格式：`dropped` 只在「本来有富格式、但被丢弃」时为 true。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RichCapture {
    pub rtf: Option<String>,
    pub html: Option<String>,
    pub dropped: bool,
}

/// 单份格式原文：空 / 超阈值 / 非 UTF-8 → None。
pub fn accept_rich(bytes: Option<&[u8]>, max_bytes: usize) -> Option<String> {
    let bytes = bytes?;
    if bytes.is_empty() || bytes.len() > max_bytes {
        return None;
    }
    match String::from_utf8(bytes.to_vec()) {
        Ok(text) if !text.is_empty() => Some(text),
        _ => None,
    }
}

/// RTF / HTML 原始字节 → 可入库的两份字符串 + 降级标记。
pub fn capture_rich(rtf: Option<&[u8]>, html: Option<&[u8]>) -> RichCapture {
    capture_rich_with_limit(rtf, html, RICH_MAX_BYTES)
}

/// 与 [`capture_rich`] 同口径，阈值可注入（单测用）。
pub fn capture_rich_with_limit(
    rtf: Option<&[u8]>,
    html: Option<&[u8]>,
    max_bytes: usize,
) -> RichCapture {
    let kept_rtf = accept_rich(rtf, max_bytes);
    let kept_html = accept_rich(html, max_bytes);
    // 空字节等于「这个格式本来就没内容」，不算降级；有内容却被丢才算。
    let had_rtf = rtf.is_some_and(|bytes| !bytes.is_empty());
    let had_html = html.is_some_and(|bytes| !bytes.is_empty());
    let dropped = (had_rtf && kept_rtf.is_none()) || (had_html && kept_html.is_none());
    RichCapture {
        rtf: kept_rtf,
        html: kept_html,
        dropped,
    }
}

/// 写回剪贴板时要不要走富格式：只要有一份原文就保留格式。
pub fn is_rich(rtf: Option<&str>, html: Option<&str>) -> bool {
    rtf.is_some_and(|value| !value.is_empty()) || html.is_some_and(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RTF: &str = r#"{\rtf1\ansi\deff0 {\fonttbl {\f0 Helvetica;}}\f0\b Hello\b0\par}"#;
    const HTML: &str = r#"<p><b>Hello</b> <a href="https://example.com">link</a></p>"#;

    #[test]
    fn both_formats_are_kept_verbatim() {
        let capture = capture_rich(Some(RTF.as_bytes()), Some(HTML.as_bytes()));
        assert_eq!(capture.rtf.as_deref(), Some(RTF));
        assert_eq!(capture.html.as_deref(), Some(HTML));
        assert!(!capture.dropped);
    }

    #[test]
    fn plain_text_copy_has_no_rich_formats() {
        let capture = capture_rich(None, None);
        assert_eq!(capture, RichCapture::default());
        assert!(!is_rich(None, None));
        assert!(!is_rich(Some(""), None));
        assert!(is_rich(Some(RTF), None));
        assert!(is_rich(None, Some(HTML)));
    }

    #[test]
    fn oversize_and_invalid_bytes_are_dropped_with_marker() {
        // 阈值 8 字节：两份都超 → 只留纯文本，dropped 置位
        let capture = capture_rich_with_limit(Some(RTF.as_bytes()), Some(HTML.as_bytes()), 8);
        assert_eq!(capture.rtf, None);
        assert_eq!(capture.html, None);
        assert!(capture.dropped);

        // 非法 UTF-8 → 丢弃并标记，不产生半截字符串
        let capture = capture_rich_with_limit(Some(&[0xff, 0xfe, 0x00]), None, 1024);
        assert_eq!(capture.rtf, None);
        assert!(capture.dropped);

        // 空字节 → 视为没有该格式，不算降级
        let capture = capture_rich_with_limit(Some(&[]), None, 1024);
        assert_eq!(capture.rtf, None);
        assert!(!capture.dropped);
    }

    #[test]
    fn one_oversize_keeps_the_other() {
        let capture =
            capture_rich_with_limit(Some(RTF.as_bytes()), Some(HTML.as_bytes()), HTML.len());
        assert_eq!(capture.rtf, None, "RTF 超阈值被丢");
        assert_eq!(capture.html.as_deref(), Some(HTML), "HTML 在阈值内仍保留");
        assert!(capture.dropped);
    }
}
