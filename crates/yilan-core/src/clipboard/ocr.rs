//! 图片 OCR 入库的纯逻辑（M16.1）：文本归一化、入队判定与重试上限。
//!
//! 只放可单测口径；排队、Vision 识别与数据库回写在 desktop / platform / store。

use crate::clipboard::model::OcrState;

/// 入库 OCR 文本最多保留的 Unicode 标量数（与竞品 prefix(10000) 同口径）。
pub const OCR_MAX_CHARS: usize = 10_000;
/// 一次入队最多尝试次数：首次 + 最多重试 1 次。
pub const MAX_OCR_ATTEMPTS: u32 = 2;

/// 识别结果归一化：去首尾空白，空文本返回 None（不伪造文本），超出截断。
pub fn normalize_ocr_text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(OCR_MAX_CHARS).collect())
}

/// 是否应为该条目入队：开关开启，且状态为 none / failed。
/// pending 与 done 不重复识别；开关关闭时新图不入队。
pub fn should_enqueue(state: OcrState, enabled: bool) -> bool {
    enabled && matches!(state, OcrState::None | OcrState::Failed)
}

/// 已尝试 `attempts_done` 次后是否还允许再试。
pub fn retry_allowed(attempts_done: u32) -> bool {
    attempts_done < MAX_OCR_ATTEMPTS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_trims_and_truncates_by_chars() {
        assert_eq!(normalize_ocr_text("  \n "), None);
        assert_eq!(
            normalize_ocr_text("  发票\n金额  "),
            Some("发票\n金额".to_string())
        );
        let long = format!("{}尾", "字".repeat(OCR_MAX_CHARS + 5));
        let kept = normalize_ocr_text(&long).unwrap();
        assert_eq!(kept.chars().count(), OCR_MAX_CHARS);
        assert!(!kept.contains('尾'));
    }

    #[test]
    fn enqueue_dedupes_pending_and_done_and_respects_switch() {
        assert!(should_enqueue(OcrState::None, true));
        assert!(should_enqueue(OcrState::Failed, true));
        assert!(!should_enqueue(OcrState::Pending, true));
        assert!(!should_enqueue(OcrState::Done, true));
        for state in [
            OcrState::None,
            OcrState::Failed,
            OcrState::Pending,
            OcrState::Done,
        ] {
            assert!(!should_enqueue(state, false));
        }
    }

    #[test]
    fn retry_at_most_once_after_first_failure() {
        assert!(retry_allowed(0));
        assert!(retry_allowed(1), "首次失败后允许重试 1 次");
        assert!(!retry_allowed(2), "第二次失败后不再重试");
    }

    #[test]
    fn ocr_state_round_trips_and_defaults_to_none() {
        for state in [
            OcrState::None,
            OcrState::Pending,
            OcrState::Done,
            OcrState::Failed,
        ] {
            assert_eq!(OcrState::parse(state.as_str()), Some(state));
        }
        assert_eq!(OcrState::parse("weird"), None);
        assert_eq!(OcrState::default(), OcrState::None);
        assert_eq!(
            serde_json::from_str::<OcrState>("\"done\"").unwrap(),
            OcrState::Done
        );
    }
}
